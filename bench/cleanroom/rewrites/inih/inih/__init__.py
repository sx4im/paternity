"""Simple callback-style INI file parser."""

from .parser import Options, ini_parse, ini_parse_file, ini_parse_stream, ini_parse_string
from .reader import INIReader

__all__ = ["INIReader", "Options", "ini_parse", "ini_parse_file", "ini_parse_stream", "ini_parse_string"]
