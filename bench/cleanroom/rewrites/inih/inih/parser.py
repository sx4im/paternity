import io
from dataclasses import dataclass


@dataclass
class Options:
    allow_multiline: bool = True
    allow_bom: bool = True
    allow_inline_comments: bool = True
    inline_comment_prefixes: str = ";"
    start_comment_prefixes: str = ";#"
    allow_no_value: bool = False
    stop_on_first_error: bool = False
    handler_lineno: bool = False
    call_handler_on_new_section: bool = False
    max_line: int = 200
    max_section: int = 50
    max_name: int = 50


def _clip(text, size):
    """Cut text to fit a C buffer of the given size in bytes, keeping whole characters."""
    data = text.encode("utf-8", "surrogateescape")
    if len(data) < size:
        return text
    return data[: size - 1].decode("utf-8", "ignore")


def _comment_at(text, options):
    """Index of an inline comment (a prefix that follows whitespace), or the length of text."""
    if options.allow_inline_comments:
        for pos in range(1, len(text)):
            if text[pos] in options.inline_comment_prefixes and text[pos - 1].isspace():
                return pos
    return len(text)


class _State:
    def __init__(self, handler, user, options):
        self.handler = handler
        self.user = user
        self.options = options
        self.section = ""
        self.name = None  # last name seen, for continuation lines
        self.lineno = 0

    def report(self, name, value):
        args = [self.user, self.section, name, value]
        if self.options.handler_lineno:
            args.append(self.lineno)
        return bool(self.handler(*args))

    def process(self, raw):
        """Handle one line and return False if it is in error."""
        options = self.options
        if self.lineno == 1 and options.allow_bom and raw.startswith("\ufeff"):
            raw = raw[1:]
        text = raw.strip()
        if not text or text[0] in options.start_comment_prefixes:
            return True
        if options.allow_multiline and self.name is not None and raw[0].isspace():
            return self.report(self.name, text[: _comment_at(text, options)].rstrip())
        if text[0] == "[":
            return self.open_section(text)
        return self.entry(text)

    def open_section(self, text):
        end = text.find("]", 1)
        self.name = None
        if end < 0:
            return False
        self.section = _clip(text[1:end], self.options.max_section)
        if self.options.call_handler_on_new_section:
            return self.report(None, None)
        return True

    def entry(self, text):
        text = text[: _comment_at(text, self.options)].rstrip()
        cuts = [pos for pos in (text.find("="), text.find(":")) if pos >= 0]
        if cuts:
            cut = min(cuts)
            name, value = text[:cut].rstrip(), text[cut + 1 :].strip()
        elif self.options.allow_no_value:
            name, value = text, None
        else:
            return False
        self.name = _clip(name, self.options.max_name)
        return self.report(self.name, value)


def ini_parse_stream(reader, stream, handler, user=None, options=None):
    """Parse lines supplied by reader(size, stream).

    Returns 0 on success, otherwise the number of the first line in error.
    """
    options = options or Options()
    state = _State(handler, user, options)
    size = options.max_line
    first_error = 0
    pending = reader(size, stream)
    while pending:
        line = pending
        if isinstance(line, bytes):
            line = line.decode("utf-8", "surrogateescape")
        state.lineno += 1
        too_long = len(line.rstrip("\r\n").encode("utf-8", "surrogateescape")) > size - 3
        # Discard whatever is left of an over-long physical line.
        ended = line.endswith("\n")
        pending = reader(size, stream)
        while too_long and not ended and pending:
            ended = pending.endswith(b"\n" if isinstance(pending, bytes) else "\n")
            pending = reader(size, stream)
        if too_long:
            line = line.encode("utf-8", "surrogateescape")[: size - 3].decode("utf-8", "ignore")
        ok = state.process(line)
        if (too_long or not ok) and not first_error:
            first_error = state.lineno
        if first_error and options.stop_on_first_error:
            break
    return first_error


def _readline(size, stream):
    return stream.readline(size - 1)


def ini_parse_file(file, handler, user=None, options=None):
    """Parse an open file object (text or binary)."""
    return ini_parse_stream(_readline, file, handler, user, options)


def ini_parse_string(string, handler, user=None, options=None):
    return ini_parse_file(io.StringIO(string), handler, user, options)


def ini_parse(filename, handler, user=None, options=None):
    """Parse the named file. Returns -1 if it cannot be opened or read."""
    try:
        with open(filename, "rb") as file:
            return ini_parse_file(file, handler, user, options)
    except OSError:
        return -1
