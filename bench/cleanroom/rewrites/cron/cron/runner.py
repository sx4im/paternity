"""The scheduler."""

import copy
import threading
from datetime import datetime, timezone

from .chain import Chain, as_job
from .logger import DefaultLogger
from .parser import (Descriptor, Dom, Dow, Hour, Minute, Month, Parser, Second,
                     standard_parser)

# Wake at least this often, so that changes to the system clock are noticed.
_MAX_SLEEP = 60.0


class Entry:
    """A scheduled job. Next and Prev are aware datetimes or None."""

    def __init__(self, ID, Schedule, Job, WrappedJob):
        self.ID = ID
        self.Schedule = Schedule
        self.Job = Job
        self.WrappedJob = WrappedJob
        self.Next = None
        self.Prev = None

    def Valid(self):
        return self.ID != 0

    def __repr__(self):
        return f"Entry(ID={self.ID}, Next={self.Next}, Prev={self.Prev})"


def WithLocation(location):
    """Set the time zone (a tzinfo or an IANA name) in which specs are interpreted."""
    def option(cron):
        if isinstance(location, str):
            from zoneinfo import ZoneInfo
            cron._location = ZoneInfo(location)
        else:
            cron._location = location
    return option


def WithParser(parser):
    def option(cron):
        cron._parser = parser
    return option


def WithSeconds():
    """Use specs with a required leading seconds field."""
    return WithParser(Parser(Second | Minute | Hour | Dom | Month | Dow | Descriptor))


def WithChain(*wrappers):
    def option(cron):
        cron._chain = Chain(*wrappers)
    return option


def WithLogger(logger):
    def option(cron):
        cron._logger = logger
    return option


class Cron:
    def __init__(self, *options):
        self._location = None  # None: the machine's local time
        self._parser = standard_parser
        self._chain = Chain()
        self._logger = DefaultLogger
        self._entries = {}
        self._last_id = 0
        self._wake = threading.Condition()
        self._running = False
        self._generation = 0
        self._jobs = 0
        self._idle = []  # events waiting for all running jobs to finish
        for option in options:
            option(self)

    def Location(self):
        return self._location

    def _now(self):
        if self._location is None:
            return datetime.now().astimezone()
        return datetime.now(self._location)

    def AddFunc(self, spec, func):
        return self.AddJob(spec, func)

    def AddJob(self, spec, job):
        """Add a job and return its ID. Raises ParseError for a bad spec."""
        return self.Schedule(self._parser.Parse(spec), job)

    def Schedule(self, schedule, job):
        job = as_job(job)
        wrapped = self._chain.Then(job)
        with self._wake:
            self._last_id += 1
            entry = Entry(self._last_id, schedule, job, wrapped)
            self._entries[entry.ID] = entry
            if self._running:
                now = self._now()
                entry.Next = schedule.Next(now)
                self._logger.Info("added", "now", now, "entry", entry.ID, "next", entry.Next)
                self._wake.notify_all()
            return entry.ID

    def Entries(self):
        """A snapshot of the entries, soonest first."""
        with self._wake:
            entries = [copy.copy(e) for e in self._entries.values()]
        return sorted(entries, key=_order)

    def Entry(self, entry_id):
        """A snapshot of one entry; an invalid Entry (ID 0) if it does not exist."""
        with self._wake:
            entry = self._entries.get(entry_id)
            return copy.copy(entry) if entry else Entry(0, None, None, None)

    def Remove(self, entry_id):
        with self._wake:
            if self._entries.pop(entry_id, None) is not None:
                self._logger.Info("removed", "entry", entry_id)
                self._wake.notify_all()

    def Start(self):
        """Start the scheduler in a background thread; no-op if already running."""
        generation = self._begin()
        if generation is not None:
            threading.Thread(target=self._loop, args=(generation,),
                             name="cron-scheduler", daemon=True).start()

    def Run(self):
        """Run the scheduler in the calling thread until Stop is called."""
        generation = self._begin()
        if generation is not None:
            self._loop(generation)

    def _begin(self):
        with self._wake:
            if self._running:
                return None
            self._running = True
            self._generation += 1
            now = self._now()
            self._logger.Info("start")
            for entry in self._entries.values():
                entry.Next = entry.Schedule.Next(now)
                self._logger.Info("schedule", "now", now, "entry", entry.ID, "next", entry.Next)
            return self._generation

    def Stop(self):
        """Stop scheduling. Running jobs continue.

        Returns a threading.Event that is set once all running jobs have finished.
        """
        done = threading.Event()
        with self._wake:
            if self._running:
                self._running = False
                self._logger.Info("stop")
                self._wake.notify_all()
            if self._jobs:
                self._idle.append(done)
            else:
                done.set()
        return done

    def _loop(self, generation):
        with self._wake:
            while self._running and self._generation == generation:
                now = self._now()
                stamp = now.timestamp()
                soonest = None
                for entry in sorted(self._entries.values(), key=_order):
                    if entry.Next is None:
                        continue
                    if entry.Next.timestamp() > stamp:
                        when = entry.Next.timestamp()
                        soonest = when if soonest is None else min(soonest, when)
                        continue
                    self._launch(entry.WrappedJob)
                    entry.Prev = entry.Next
                    entry.Next = entry.Schedule.Next(now)
                    self._logger.Info("run", "now", now, "entry", entry.ID, "next", entry.Next)
                    if entry.Next is not None:
                        when = entry.Next.timestamp()
                        soonest = when if soonest is None else min(soonest, when)
                delay = _MAX_SLEEP
                if soonest is not None:
                    delay = min(delay, max(0.0, soonest - self._now().timestamp()))
                self._wake.wait(delay)

    def _launch(self, job):
        """Start a job in its own thread. The caller holds the lock."""
        def run():
            try:
                job.Run()
            finally:
                with self._wake:
                    self._jobs -= 1
                    if not self._jobs:
                        for event in self._idle:
                            event.set()
                        self._idle.clear()

        self._jobs += 1
        threading.Thread(target=run, name="cron-job").start()


def _order(entry):
    if entry.Next is None:
        return (1, datetime.max.replace(tzinfo=timezone.utc).timestamp(), entry.ID)
    return (0, entry.Next.timestamp(), entry.ID)


def New(*options):
    return Cron(*options)
