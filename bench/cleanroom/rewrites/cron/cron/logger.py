"""Leveled key/value logging."""

import logging
from datetime import datetime


class Logger:
    """Interface: info and error messages with alternating keys and values."""

    def Info(self, msg, *keys_and_values):
        raise NotImplementedError

    def Error(self, err, msg, *keys_and_values):
        raise NotImplementedError


def _format(msg, keys_and_values):
    pairs = []
    for i in range(0, len(keys_and_values), 2):
        value = keys_and_values[i + 1] if i + 1 < len(keys_and_values) else "(MISSING)"
        if isinstance(value, datetime):
            value = value.isoformat()
        pairs.append(f"{keys_and_values[i]}={value}")
    return ", ".join([msg] + pairs)


class _PrintfLogger(Logger):
    def __init__(self, target, verbose):
        if isinstance(target, logging.Logger):
            self._info = lambda line: target.info("%s", line)
            self._error = lambda line: target.error("%s", line)
        else:
            self._info = self._error = target
        self._verbose = verbose

    def Info(self, msg, *keys_and_values):
        if self._verbose:
            self._info(_format(msg, keys_and_values))

    def Error(self, err, msg, *keys_and_values):
        self._error(_format(msg, ("error", err) + keys_and_values))


def PrintfLogger(target):
    """Log errors only, to a logging.Logger or a callable taking one string."""
    return _PrintfLogger(target, False)


def VerbosePrintfLogger(target):
    """Log everything, to a logging.Logger or a callable taking one string."""
    return _PrintfLogger(target, True)


DefaultLogger = PrintfLogger(logging.getLogger("cron"))
DiscardLogger = PrintfLogger(lambda line: None)
