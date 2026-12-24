import re
from urllib.parse import quote_plus

from .errors import MuxError
from .http import URL, as_handler
from .template import compile_template


class RouteMatch:
    def __init__(self):
        self.Route = None
        self.Handler = None
        self.Vars = {}
        self.MatchErr = None
        self.middlewares = []


def _pairs(items):
    if len(items) % 2:
        raise MuxError("expected key/value pairs, got an odd number of arguments")
    return list(zip(items[::2], items[1::2]))


class Route:
    def __init__(self, router):
        self._router = router
        self._handler = None
        self._name = ""
        self._path = None
        self._is_prefix = False
        self._host = None
        self._methods = None
        self._schemes = []
        self._headers = []  # (name, exact value or None, compiled regexp or None)
        self._queries = []  # (key, value template)
        self._custom = []
        self._build_only = False
        self._subrouter = None

    # configuration

    def Handler(self, handler):
        self._handler = as_handler(handler)
        return self

    HandlerFunc = Handler

    def GetHandler(self):
        return self._handler

    def Name(self, name):
        if self._name:
            raise MuxError(f"route is already named {self._name!r}")
        self._name = name
        self._router._names[name] = self
        return self

    def GetName(self):
        return self._name

    def Path(self, template):
        return self._set_path(template, False)

    def PathPrefix(self, template):
        return self._set_path(template, True)

    def _set_path(self, template, prefix):
        if template and not template.startswith("/"):
            raise MuxError(f"path must begin with a slash: {template!r}")
        self._path, self._is_prefix = template, prefix
        self._path_matcher()  # reject bad templates now
        return self

    def Host(self, template):
        compile_template(template, "[^.]+", False, re.IGNORECASE)
        self._host = template
        return self

    def Methods(self, *methods):
        self._methods = [m.upper() for m in methods]
        return self

    def Schemes(self, *schemes):
        self._schemes = [s.lower() for s in schemes]
        return self

    def Headers(self, *pairs):
        self._headers += [(k, v, None) for k, v in _pairs(pairs)]
        return self

    def HeadersRegexp(self, *pairs):
        for name, pattern in _pairs(pairs):
            try:
                self._headers.append((name, None, re.compile(pattern)))
            except re.error as exc:
                raise MuxError(f"bad header pattern {pattern!r}: {exc}") from exc
        return self

    def Queries(self, *pairs):
        for key, value in _pairs(pairs):
            compile_template(value, ".*")
            self._queries.append((key, value))
        return self

    def MatcherFunc(self, func):
        self._custom.append(func)
        return self

    def BuildOnly(self):
        self._build_only = True
        return self

    def Subrouter(self):
        from .router import Router

        self._subrouter = Router(parent=self)
        return self._subrouter

    # inherited properties

    def _chain(self):
        """This route preceded by the routes it is nested under."""
        parent = self._router._parent
        return (parent._chain() if parent else []) + [self]

    def _full_path(self):
        full, prefix = None, False
        for route in self._chain():
            if route._path is None:
                continue
            base = full or ""
            if base.endswith("/") and route._path.startswith("/"):
                base = base[:-1]
            full, prefix = base + route._path, route._is_prefix
        return full, prefix

    def _path_matcher(self):
        full, prefix = self._full_path()
        return None if full is None else compile_template(full, "[^/]+", prefix)

    def _host_matcher(self):
        for route in reversed(self._chain()):
            if route._host is not None:
                return compile_template(route._host, "[^.]+", False, re.IGNORECASE)
        return None

    def _query_matchers(self):
        return [(k, compile_template(v, ".*")) for route in self._chain() for k, v in route._queries]

    # matching

    def _match_conditions(self, request):
        """Test everything but the method. Returns variables, or None."""
        found = {}
        if self._host is not None:
            host = request.Host or ""
            if ":" not in re.sub(r"\{.*\}", "", self._host):
                host = re.sub(r":\d*$", "", host)
            values = self._host_matcher().match(host)
            if values is None:
                return None
            found.update(values)
        if self._path is not None:
            values = self._path_matcher().match(request.URL.Path)
            if values is None:
                return None
            found.update(values)
        if self._schemes and (request.URL.Scheme or "http").lower() not in self._schemes:
            return None
        for name, expected, pattern in self._headers:
            present = request.Header.Values(name)
            if not present:
                return None
            if pattern is not None:
                if not any(pattern.search(v) for v in present):
                    return None
            elif expected and expected not in present:
                return None
        if self._queries:
            query = request.URL.Query()
            for key, source in self._queries:
                template = compile_template(source, ".*")
                for candidate in query.get(key, []):
                    values = {} if source == "" else template.match(candidate)
                    if values is not None:
                        found.update(values)
                        break
                else:
                    return None
        probe = RouteMatch()
        if not all(func(request, probe) for func in self._custom):
            return None
        return found

    def Match(self, request, match):
        if self._build_only:
            return False
        found = self._match_conditions(request)
        if found is None:
            return False
        wrong_method = self._methods is not None and request.Method not in self._methods
        if self._subrouter is not None:
            if wrong_method:
                return False
            if not self._subrouter.Match(request, match):
                return False
            match.Vars = {**found, **match.Vars}
            return True
        if self._handler is None:
            return False
        if wrong_method:
            match.MatchErr = "method not allowed"
            return False
        match.Route, match.Handler, match.Vars = self, self._handler, found
        match.MatchErr = None
        return True

    # reversing

    def _values(self, pairs):
        return {str(k): str(v) for k, v in _pairs(pairs)}

    def _scheme(self):
        for route in reversed(self._chain()):
            if route._schemes:
                return route._schemes[0]
        return "http"

    def URL(self, *pairs):
        values = self._values(pairs)
        host, path, queries = self._host_matcher(), self._path_matcher(), self._query_matchers()
        url = URL()
        if host:
            url.Scheme, url.Host = self._scheme(), host.build(values)
        if path:
            url.Path = path.build(values)
        url.RawQuery = "&".join(f"{quote_plus(k)}={quote_plus(t.build(values))}" for k, t in queries)
        return url

    def URLHost(self, *pairs):
        host = self._host_matcher()
        if host is None:
            raise MuxError("route has no host template")
        return URL(self._scheme(), host.build(self._values(pairs)), "/")

    def URLPath(self, *pairs):
        path = self._path_matcher()
        if path is None:
            raise MuxError("route has no path template")
        return URL(Path=path.build(self._values(pairs)))

    # introspection

    def GetVarNames(self):
        templates = [self._host_matcher(), self._path_matcher()]
        templates += [t for _, t in self._query_matchers()]
        return [name for t in templates if t for name in t.names]

    def GetPathTemplate(self):
        path = self._path_matcher()
        if path is None:
            raise MuxError("route has no path")
        return path.source

    def GetPathRegexp(self):
        path = self._path_matcher()
        if path is None:
            raise MuxError("route has no path")
        return path.regexp

    def GetHostTemplate(self):
        host = self._host_matcher()
        if host is None:
            raise MuxError("route has no host")
        return host.source

    def GetQueriesTemplates(self):
        queries = self._query_matchers()
        if not queries:
            raise MuxError("route has no queries")
        return [f"{k}={t.source}" for k, t in queries]

    def GetQueriesRegexp(self):
        queries = self._query_matchers()
        if not queries:
            raise MuxError("route has no queries")
        return [f"^{re.escape(k)}={t.regexp[1:]}" for k, t in queries]

    def GetMethods(self):
        if self._methods is None:
            raise MuxError("route has no methods")
        return list(self._methods)
