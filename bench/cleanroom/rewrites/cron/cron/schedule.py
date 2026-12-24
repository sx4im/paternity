"""Schedules: each one answers "when is the next activation after t?"."""

from datetime import datetime, timedelta, timezone

# Longest gap between matches that is searched before giving up (leap days).
_HORIZON_YEARS = 9
# Bound on how far a clock change can reorder wall-clock times.
_SHIFT = timedelta(hours=3)


class Schedule:
    def Next(self, t):
        """Return the first activation strictly after t, or None if there is none."""
        raise NotImplementedError


class ConstantDelaySchedule(Schedule):
    """Fires every `delay`, measured from the time it is asked."""

    def __init__(self, delay):
        if delay <= timedelta(0):
            raise ValueError("the interval must be positive")
        self.delay = delay

    def Next(self, t):
        # Add in UTC so that clock changes do not alter the interval.
        later = t.astimezone(timezone.utc) + self.delay
        return later.astimezone(t.tzinfo)


def Every(delay):
    return ConstantDelaySchedule(delay)


def _instants(wall, zone, both):
    """The instants at which the clock in `zone` (None: local) shows `wall`."""
    found = []
    for fold in (0, 1):
        stamp = wall.replace(tzinfo=zone, fold=fold).timestamp()
        shown = datetime.fromtimestamp(stamp, zone).replace(tzinfo=None)
        if shown == wall and stamp not in found:
            found.append(stamp)
    found.sort()
    return found if both else found[:1]


class SpecSchedule(Schedule):
    """A schedule defined by sets of permitted field values."""

    def __init__(self, second, minute, hour, dom, month, dow,
                 dom_star, dow_star, hour_star, location=None):
        self.second = frozenset(second)
        self.minute = frozenset(minute)
        self.hour = frozenset(hour)
        self.dom = frozenset(dom)
        self.month = frozenset(month)
        self.dow = frozenset(dow)
        self.dom_star = dom_star
        self.dow_star = dow_star
        self.hour_star = hour_star
        self.location = location  # None: use the zone of the time passed in

    def _day_matches(self, t):
        in_dom = t.day in self.dom
        in_dow = t.isoweekday() % 7 in self.dow
        # As in standard cron: if both fields are restricted, either may match.
        if self.dom_star or self.dow_star:
            return in_dom and in_dow
        return in_dom or in_dow

    def _next_wall(self, t, last_year):
        """The first matching naive wall-clock time at or after t."""
        while t.year <= last_year:
            if t.month not in self.month:
                year, month = (t.year + 1, 1) if t.month == 12 else (t.year, t.month + 1)
                t = datetime(year, month, 1)
            elif not self._day_matches(t):
                t = datetime(t.year, t.month, t.day) + timedelta(days=1)
            elif t.hour not in self.hour:
                t = t.replace(minute=0, second=0) + timedelta(hours=1)
            elif t.minute not in self.minute:
                t = t.replace(second=0) + timedelta(minutes=1)
            elif t.second not in self.second:
                t += timedelta(seconds=1)
            else:
                return t
        return None

    def Next(self, t):
        origin = t.astimezone() if t.tzinfo is None else t
        # A naive or system-local time is interpreted by the machine's zone rules.
        zone = self.location
        if zone is None and t.tzinfo is not None and not _is_fixed_local(t):
            zone = t.tzinfo
        after = origin.timestamp()
        here = datetime.fromtimestamp(after, zone).replace(tzinfo=None, microsecond=0)
        wall = here - _SHIFT
        last_year = here.year + _HORIZON_YEARS
        best = best_wall = None
        while True:
            wall = self._next_wall(wall, last_year)
            if wall is None or (best_wall is not None and wall > best_wall + _SHIFT):
                break
            # Wildcard-hour schedules also run during a repeated hour; others run once.
            for stamp in _instants(wall, zone, self.hour_star):
                if stamp > after and (best is None or stamp < best):
                    best, best_wall = stamp, wall
            wall += timedelta(seconds=1)
        if best is None:
            return None
        if t.tzinfo is None or zone is None:
            return datetime.fromtimestamp(best).astimezone()
        return datetime.fromtimestamp(best, t.tzinfo)


def _is_fixed_local(t):
    """Whether t carries the fixed offset that astimezone() attaches to local times."""
    return isinstance(t.tzinfo, timezone) and t.utcoffset() == t.astimezone().utcoffset()
