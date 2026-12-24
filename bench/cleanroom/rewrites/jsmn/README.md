# jsmn (Go)

A small, incremental JSON tokenizer. Tokens point into the input; they hold no data.

```go
p := jsmn.NewParser()
n, err := p.Parse(data, nil) // count the tokens needed
p.Init()
tokens := make([]jsmn.Token, n)
n, err = p.Parse(data, tokens)
```

- `Start` is inclusive and `End` exclusive; string tokens exclude the quotes.
- `Size` is the number of items: elements of an array, key-value pairs of an object, 0 otherwise.
- On `ErrPart` or `ErrNoMem`, call `Parse` again with the same parser, passing the whole input
  so far (and a larger token slice that keeps the earlier tokens).
- Input is validated. Several top-level values in a row are accepted.
