# inih (Python)

```python
import inih

def handler(user, section, name, value):
    user[(section, name)] = value
    return True

config = {}
error = inih.ini_parse("test.ini", handler, config)  # 0 ok, -1 cannot read, else first bad line

reader = inih.INIReader("test.ini")
reader.GetInteger("protocol", "version", -1)
```

Also `ini_parse_file`, `ini_parse_string` and `ini_parse_stream(reader, stream, handler, user)`,
where `reader(size, stream)` returns up to `size - 1` characters like `fgets`, or an empty value at
the end.

The C compile-time options are fields of `inih.Options`, passed as `options=`: `allow_multiline`,
`allow_bom`, `allow_inline_comments`, `inline_comment_prefixes`, `start_comment_prefixes`,
`allow_no_value`, `stop_on_first_error`, `handler_lineno`, `call_handler_on_new_section`,
`max_line`, `max_section`, `max_name`. The C memory options have no counterpart.
