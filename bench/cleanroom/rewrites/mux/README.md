# mux (Python)

```python
import mux

def article(w, r):
    w.Write("Category: " + mux.Vars(r)["category"])

r = mux.NewRouter()
r.HandleFunc("/articles/{category}/{id:[0-9]+}", article).Methods("GET").Name("article")
print(r.Get("article").URL("category", "tech", "id", "42"))
mux.ListenAndServe(":8000", r)
```

Method names follow the Go API. Where Go returns an error, this library raises `mux.MuxError`.
A handler is a callable `(w, r)` or an object with `ServeHTTP(w, r)`. A `Router` is also a WSGI
application. File serving (`http.FileServer`, `http.StripPrefix`) is not part of the router and is
not provided. Variable patterns use Python `re` syntax.
