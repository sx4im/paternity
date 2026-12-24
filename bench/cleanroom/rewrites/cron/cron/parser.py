"""Parsing of cron expressions."""

import re
from datetime import timedelta
from zoneinfo import ZoneInfo

from .schedule import Every, SpecSchedule

Second = 1
SecondOptional = 2
Minute = 4
Hour = 8
Dom = 16
Month = 32
Dow = 64
Descriptor = 128


class ParseError(ValueError):
    pass


_MONTHS = {n: i for i, n in enumerate(
    "jan feb mar apr may jun jul aug sep oct nov dec".split(), 1)}
_DAYS = {n: i for i, n in enumerate("sun mon tue wed thu fri sat".split())}

# name, flag, low, high, names, default when the field is not configured
_FIELDS = (
    ("second", Second, 0, 59, {}, "0"),
    ("minute", Minute, 0, 59, {}, "0"),
    ("hour", Hour, 0, 23, {}, "0"),
    ("day of month", Dom, 1, 31, {}, "*"),
    ("month", Month, 1, 12, _MONTHS, "*"),
    ("day of week", Dow, 0, 6, _DAYS, "*"),
)

_DESCRIPTORS = {
    "@yearly": "0 0 0 1 1 *",
    "@annually": "0 0 0 1 1 *",
    "@monthly": "0 0 0 1 * *",
    "@weekly": "0 0 0 * * 0",
    "@daily": "0 0 0 * * *",
    "@midnight": "0 0 0 * * *",
    "@hourly": "0 0 * * * *",
}

_UNITS = {"ns": 1e-9, "us": 1e-6, "µs": 1e-6, "μs": 1e-6, "ms": 1e-3,
          "s": 1, "m": 60, "h": 3600}
_PART = re.compile(r"(\d+(?:\.\d*)?|\.\d+)(ns|us|µs|μs|ms|s|m|h)")


def _duration(text):
    """Parse a Go-style duration such as 1h30m10s."""
    body = text[1:] if text[:1] == "+" else text
    seconds, pos = 0.0, 0
    while pos < len(body):
        match = _PART.match(body, pos)
        if not match:
            raise ParseError(f"invalid duration: {text!r}")
        seconds += float(match[1]) * _UNITS[match[2]]
        pos = match.end()
    if not body or seconds < 1e-6:
        raise ParseError(f"the duration must be positive: {text!r}")
    return timedelta(seconds=seconds)


def _value(text, names, field):
    if text.lower() in names:
        return names[text.lower()]
    if not (text.isascii() and text.isdigit()):
        raise ParseError(f"invalid value {text!r} in {field} field")
    return int(text)


def _field(text, name, low, high, names):
    """Return (set of values, whether the field is an unrestricted wildcard)."""
    values, star = set(), False
    for item in text.split(","):
        span, slash, step_text = item.partition("/")
        step = 1
        if slash:
            step = _value(step_text, {}, name)
            if step == 0:
                raise ParseError(f"step of zero in {name} field: {item!r}")
        if span == "*" or (span == "?" and name.startswith("day")):
            first, last = low, high
            star = star or step == 1
        else:
            start, dash, end = span.partition("-")
            first = _value(start, names, name)
            if dash:
                last = _value(end, names, name)
            else:
                last = high if slash else first
        if first < low or last > high:
            raise ParseError(f"value out of range [{low}, {high}] in {name} field: {item!r}")
        if first > last:
            raise ParseError(f"range runs backwards in {name} field: {item!r}")
        values.update(range(first, last + 1, step))
    return values, star


class Parser:
    def __init__(self, options):
        if options & Second and options & SecondOptional:
            raise ValueError("Second and SecondOptional are mutually exclusive")
        self.options = options

    def Parse(self, spec):
        """Turn a spec into a Schedule, raising ParseError if it is invalid."""
        fields = spec.split()
        if not fields:
            raise ParseError("empty spec string")

        location = None
        if fields[0].startswith(("TZ=", "CRON_TZ=")):
            zone = fields.pop(0).split("=", 1)[1]
            try:
                location = ZoneInfo(zone)
            except Exception as exc:
                raise ParseError(f"unknown time zone {zone!r}") from exc
            if not fields:
                raise ParseError("missing schedule after the time zone")

        if fields[0].startswith("@"):
            if not self.options & Descriptor:
                raise ParseError(f"descriptors are not accepted: {spec!r}")
            if fields[0] == "@every" and len(fields) == 2:
                return Every(_duration(fields[1]))
            if len(fields) != 1 or fields[0] not in _DESCRIPTORS:
                raise ParseError(f"unrecognized descriptor: {spec!r}")
            return self._build(_DESCRIPTORS[fields[0]].split(), location)

        options = self.options
        wanted = [flag for _, flag, *_ in _FIELDS
                  if options & flag or (flag == Second and options & SecondOptional)]
        fewest = len(wanted) - (1 if options & SecondOptional else 0)
        if not fewest <= len(fields) <= len(wanted):
            count = str(fewest) if fewest == len(wanted) else f"{fewest} to {len(wanted)}"
            raise ParseError(f"expected {count} fields, found {len(fields)}: {spec!r}")
        if len(fields) < len(wanted):
            wanted = wanted[1:]  # the optional seconds field was left out
        given = dict(zip(wanted, fields))
        return self._build([given.get(flag, default)
                            for _, flag, _, _, _, default in _FIELDS], location)

    def _build(self, texts, location):
        parsed = [_field(text, name, low, high, names)
                  for text, (name, _, low, high, names, _) in zip(texts, _FIELDS)]
        sets = [values for values, _ in parsed]
        return SpecSchedule(*sets, dom_star=parsed[3][1], dow_star=parsed[5][1],
                            hour_star=parsed[2][1], location=location)


def NewParser(options):
    return Parser(options)


standard_parser = Parser(Minute | Hour | Dom | Month | Dow | Descriptor)


def ParseStandard(spec):
    return standard_parser.Parse(spec)
