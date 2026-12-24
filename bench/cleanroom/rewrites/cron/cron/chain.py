"""Jobs and the wrappers that add behaviour to them."""

import threading
import time
import traceback

from .logger import DefaultLogger


class Job:
    """Anything with a Run() method."""

    def Run(self):
        raise NotImplementedError


class FuncJob(Job):
    def __init__(self, func):
        self.func = func

    def Run(self):
        self.func()

    def __repr__(self):
        return f"FuncJob({getattr(self.func, '__name__', self.func)!s})"


def as_job(job):
    if callable(getattr(job, "Run", None)):
        return job
    if callable(job):
        return FuncJob(job)
    raise TypeError("a job must be callable or have a Run() method")


class Chain:
    """A sequence of wrappers; the first one given is the outermost."""

    def __init__(self, *wrappers):
        self.wrappers = tuple(wrappers)

    def Then(self, job):
        job = as_job(job)
        for wrapper in reversed(self.wrappers):
            job = wrapper(job)
        return job


def NewChain(*wrappers):
    return Chain(*wrappers)


def Recover(logger=DefaultLogger):
    """Catch and log exceptions raised by the job."""
    def wrap(job):
        def run():
            try:
                job.Run()
            except Exception as exc:
                logger.Error(exc, "panic", "stack", "...\n" + traceback.format_exc())
        return FuncJob(run)
    return wrap


def DelayIfStillRunning(logger=DefaultLogger):
    """Serialise runs: a new run waits until the previous one has finished."""
    def wrap(job):
        lock = threading.Lock()

        def run():
            start = time.monotonic()
            with lock:
                delay = time.monotonic() - start
                if delay > 60:
                    logger.Info("delay", "duration", delay)
                job.Run()
        return FuncJob(run)
    return wrap


def SkipIfStillRunning(logger=DefaultLogger):
    """Drop a run if the previous one has not finished."""
    def wrap(job):
        lock = threading.Lock()

        def run():
            if not lock.acquire(blocking=False):
                logger.Info("skip")
                return
            try:
                job.Run()
            finally:
                lock.release()
        return FuncJob(run)
    return wrap


def LogInvocations(logger=DefaultLogger):
    """Log the start and end of each run."""
    def wrap(job):
        def run():
            logger.Info("job start", "job", job)
            start = time.monotonic()
            try:
                job.Run()
            finally:
                logger.Info("job end", "job", job, "duration", time.monotonic() - start)
        return FuncJob(run)
    return wrap


def OnCompletion(callback):
    """Call callback(job, exception_or_None) after each run."""
    def wrap(job):
        def run():
            try:
                job.Run()
            except BaseException as exc:
                callback(job, exc)
                raise
            callback(job, None)
        return FuncJob(run)
    return wrap
