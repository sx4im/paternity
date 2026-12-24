"""Parsing of "{name}" and "{name:pattern}" templates."""

import re
from functools import lru_cache

from .errors import MuxError


class Template:
    def __init__(self, source, default, prefix=False, flags=0):
        self.source = source
        self.names = []
        self._parts = []  # literal strings and (name, compiled pattern) pairs
        regex = []
        depth = 0
        start = 0
        for pos, char in enumerate(source):
            if char == "{":
                if depth == 0:
                    self._parts.append(source[start:pos])
                    regex.append(re.escape(source[start:pos]))
                    start = pos + 1
                depth += 1
            elif char == "}":
                depth -= 1
                if depth < 0:
                    raise MuxError(f"stray closing brace in {source!r}")
                if depth == 0:
                    name, colon, pattern = source[start:pos].partition(":")
                    if not name or (colon and not pattern):
                        raise MuxError(f"empty variable name or pattern in {source!r}")
                    pattern = pattern or default
                    try:
                        compiled = re.compile(pattern)
                    except re.error as exc:
                        raise MuxError(f"bad pattern for {name!r}: {exc}") from exc
                    regex.append(f"(?P<v{len(self.names)}>{pattern})")
                    self.names.append(name)
                    self._parts.append((name, compiled))
                    start = pos + 1
        if depth:
            raise MuxError(f"unclosed brace in {source!r}")
        self._parts.append(source[start:])
        regex.append(re.escape(source[start:]))
        self.regexp = "^" + "".join(regex) + ("" if prefix else "$")
        self._matcher = re.compile(self.regexp, flags)

    def match(self, text):
        found = self._matcher.match(text)
        if found is None:
            return None
        return {name: found.group(f"v{i}") for i, name in enumerate(self.names)}

    def build(self, values):
        out = []
        for part in self._parts:
            if isinstance(part, str):
                out.append(part)
                continue
            name, pattern = part
            if name not in values:
                raise MuxError(f"no value given for variable {name!r}")
            if not pattern.fullmatch(values[name]):
                raise MuxError(f"value {values[name]!r} is not valid for variable {name!r}")
            out.append(values[name])
        return "".join(out)


@lru_cache(maxsize=1024)
def compile_template(source, default, prefix=False, flags=0):
    return Template(source, default, prefix, flags)
