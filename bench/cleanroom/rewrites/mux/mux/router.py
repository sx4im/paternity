from .http import HandlerFunc, as_handler, serve_wsgi
from .route import Route, RouteMatch

_VARS = "mux.vars"


def Vars(request):
    """The route variables of the current request."""
    return request.context.get(_VARS, {})


def _not_found(w, r):
    w.Header().Set("Content-Type", "text/plain; charset=utf-8")
    w.WriteHeader(404)
    w.Write("404 page not found\n")


def _not_allowed(w, r):
    w.WriteHeader(405)


class Router:
    def __init__(self, parent=None):
        self._parent = parent
        self._routes = []
        self._middlewares = []
        self._names = parent._router._names if parent else {}
        self.NotFoundHandler = None
        self.MethodNotAllowedHandler = None

    def NewRoute(self):
        route = Route(self)
        self._routes.append(route)
        return route

    def Handle(self, path, handler):
        return self.NewRoute().Path(path).Handler(handler)

    HandleFunc = Handle

    def Path(self, template):
        return self.NewRoute().Path(template)

    def PathPrefix(self, template):
        return self.NewRoute().PathPrefix(template)

    def Host(self, template):
        return self.NewRoute().Host(template)

    def Methods(self, *methods):
        return self.NewRoute().Methods(*methods)

    def Schemes(self, *schemes):
        return self.NewRoute().Schemes(*schemes)

    def Headers(self, *pairs):
        return self.NewRoute().Headers(*pairs)

    def HeadersRegexp(self, *pairs):
        return self.NewRoute().HeadersRegexp(*pairs)

    def Queries(self, *pairs):
        return self.NewRoute().Queries(*pairs)

    def MatcherFunc(self, func):
        return self.NewRoute().MatcherFunc(func)

    def Name(self, name):
        return self.NewRoute().Name(name)

    def Get(self, name):
        return self._names.get(name)

    def Use(self, *middlewares):
        self._middlewares.extend(middlewares)

    def Walk(self, visit, _ancestors=()):
        for route in self._routes:
            visit(route, self, list(_ancestors))
            if route._subrouter is not None:
                route._subrouter.Walk(visit, (*_ancestors, route))

    def Match(self, request, match):
        for route in self._routes:
            if route.Match(request, match):
                match.middlewares = self._middlewares + match.middlewares
                return True
        if match.MatchErr and self.MethodNotAllowedHandler:
            match.Handler = as_handler(self.MethodNotAllowedHandler)
        elif not match.MatchErr and self.NotFoundHandler and self._parent:
            # A subrouter's own fallback applies once its parent route matched.
            match.Handler = as_handler(self.NotFoundHandler)
            return True
        return False

    def ServeHTTP(self, w, request):
        match = RouteMatch()
        if self.Match(request, match):
            request.context[_VARS] = match.Vars
            handler = match.Handler
            for middleware in reversed(match.middlewares):
                handler = as_handler(middleware(handler))
        elif match.MatchErr:
            handler = match.Handler or HandlerFunc(_not_allowed)
        else:
            handler = as_handler(self.NotFoundHandler or _not_found)
        handler.ServeHTTP(w, request)

    def __call__(self, environ, start_response):
        return serve_wsgi(self, environ, start_response)


def NewRouter():
    return Router()


def CORSMethodMiddleware(router):
    """Set Access-Control-Allow-Methods for paths that accept OPTIONS."""

    def middleware(next_handler):
        def handle(w, request):
            methods = []

            def collect(route, owner, ancestors):
                if route._methods is None or route._subrouter is not None:
                    return
                chain = [*ancestors, route]
                if all(r._match_conditions(request) is not None for r in chain):
                    methods.extend(m for m in route._methods if m not in methods)

            router.Walk(collect)
            if "OPTIONS" in methods:
                w.Header().Set("Access-Control-Allow-Methods", ",".join(methods))
            next_handler.ServeHTTP(w, request)

        return HandlerFunc(handle)

    return middleware
