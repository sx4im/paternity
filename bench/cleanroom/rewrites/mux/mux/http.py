"""Small request and response types, plus a WSGI bridge."""

from dataclasses import dataclass
from http import HTTPStatus
from urllib.parse import parse_qs, quote, urlsplit


@dataclass
class URL:
    Scheme: str = ""
    Host: str = ""
    Path: str = ""
    RawQuery: str = ""

    def Query(self):
        return parse_qs(self.RawQuery, keep_blank_values=True)

    def String(self):
        return str(self)

    def __str__(self):
        text = ""
        if self.Host:
            text = (self.Scheme + ":" if self.Scheme else "") + "//" + self.Host
        text += quote(self.Path, safe="/:@!$&'()*+,;=-._~")
        if self.RawQuery:
            text += "?" + self.RawQuery
        return text


class Headers:
    """Case-insensitive header map that keeps repeated values."""

    def __init__(self, initial=None):
        self._items = {}
        for name, value in (initial or {}).items():
            self.Add(name, value)

    def Add(self, name, value):
        self._items.setdefault(name.lower(), (name, []))[1].append(value)

    def Set(self, name, value):
        self._items[name.lower()] = (name, [value])

    def Get(self, name):
        values = self.Values(name)
        return values[0] if values else ""

    def Values(self, name):
        return list(self._items.get(name.lower(), (name, []))[1])

    def Del(self, name):
        self._items.pop(name.lower(), None)

    def items(self):
        return [(name, value) for name, values in self._items.values() for value in values]


class Request:
    def __init__(self, method, target, headers=None, body=b"", host="", scheme=""):
        parts = urlsplit(target)
        self.Method = method.upper()
        self.URL = URL(parts.scheme or scheme, parts.netloc, parts.path or "/", parts.query)
        self.Header = headers if isinstance(headers, Headers) else Headers(headers)
        self.Host = host or parts.netloc or self.Header.Get("Host")
        self.RequestURI = (parts.path or "/") + ("?" + parts.query if parts.query else "")
        self.Body = body
        self.ProtoMajor = 1
        self.context = {}


class ResponseWriter:
    """Buffers a response. The first status written wins."""

    def __init__(self):
        self._headers = Headers()
        self._chunks = []
        self.status = None

    def Header(self):
        return self._headers

    def WriteHeader(self, status):
        if self.status is None:
            self.status = int(status)

    def Write(self, data):
        self.WriteHeader(200)
        chunk = data.encode() if isinstance(data, str) else bytes(data)
        self._chunks.append(chunk)
        return len(chunk)

    @property
    def body(self):
        return b"".join(self._chunks)


class HandlerFunc:
    def __init__(self, func):
        self.func = func

    def ServeHTTP(self, w, r):
        self.func(w, r)

    __call__ = ServeHTTP


def as_handler(value):
    if hasattr(value, "ServeHTTP"):
        return value
    if callable(value):
        return HandlerFunc(value)
    raise TypeError(f"not a handler: {value!r}")


def request_from_environ(environ):
    headers = Headers()
    for key, value in environ.items():
        if key.startswith("HTTP_"):
            headers.Add(key[5:].replace("_", "-").title(), value)
        elif key in ("CONTENT_TYPE", "CONTENT_LENGTH") and value:
            headers.Add(key.replace("_", "-").title(), value)
    length = int(environ.get("CONTENT_LENGTH") or 0)
    body = environ["wsgi.input"].read(length) if length else b""
    path = (environ.get("SCRIPT_NAME", "") + environ.get("PATH_INFO", "")) or "/"
    target = quote(path.encode("latin-1"), safe="/:@!$&'()*+,;=-._~")
    if environ.get("QUERY_STRING"):
        target += "?" + environ["QUERY_STRING"]
    request = Request(environ["REQUEST_METHOD"], target, headers, body,
                      host=environ.get("HTTP_HOST") or environ.get("SERVER_NAME", ""),
                      scheme=environ.get("wsgi.url_scheme", "http"))
    request.URL.Path = path.encode("latin-1").decode("utf-8", "replace")
    return request


def serve_wsgi(handler, environ, start_response):
    writer = ResponseWriter()
    handler.ServeHTTP(writer, request_from_environ(environ))
    writer.WriteHeader(200)
    try:
        reason = HTTPStatus(writer.status).phrase
    except ValueError:
        reason = "Unknown"
    headers = writer.Header()
    if writer.body and not headers.Get("Content-Type"):
        headers.Set("Content-Type", "text/plain; charset=utf-8")
    headers.Set("Content-Length", str(len(writer.body)))
    start_response(f"{writer.status} {reason}", headers.items())
    return [writer.body]


def ListenAndServe(addr, handler):
    """Serve a handler on "host:port" until interrupted."""
    from wsgiref.simple_server import make_server

    host, _, port = addr.rpartition(":")

    def app(environ, start_response):
        return serve_wsgi(handler, environ, start_response)

    with make_server(host, int(port), app) as server:
        server.serve_forever()
