from dataclasses import replace

from .parser import Options, ini_parse


class INIReader:
    """Read a whole INI file and look values up by section and name."""

    def __init__(self, filename, options=None):
        self._values = {}
        options = replace(options or Options(), handler_lineno=False, call_handler_on_new_section=False)
        self._error = ini_parse(filename, self._store, None, options)

    def _store(self, user, section, name, value):
        key = (section, name)
        value = value or ""
        # Repeated names and continuation lines accumulate, one per line.
        self._values[key] = self._values[key] + "\n" + value if key in self._values else value
        return True

    def ParseError(self):
        return self._error

    def Get(self, section, name, default_value):
        return self._values.get((section, name), default_value)

    def _convert(self, section, name, default_value, convert):
        text = self._values.get((section, name))
        if text is None:
            return default_value
        try:
            return convert(text)
        except (ValueError, KeyError):
            return default_value

    def GetInteger(self, section, name, default_value):
        def integer(text):
            base = 16 if text.lstrip("+-").lower().startswith("0x") else 10
            return int(text, base)

        return self._convert(section, name, default_value, integer)

    def GetReal(self, section, name, default_value):
        return self._convert(section, name, default_value, float)

    def GetBoolean(self, section, name, default_value):
        words = {"true": True, "yes": True, "on": True, "1": True,
                 "false": False, "no": False, "off": False, "0": False}
        return self._convert(section, name, default_value, lambda t: words[t.lower()])
