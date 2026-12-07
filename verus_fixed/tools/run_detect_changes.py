"""Run code_change_detection/detect_changes.py unmodified, but let it read binary files.

The script reads every file under tests/ with `open(path).read()` (UTF-8, strict), which raises
UnicodeDecodeError on upstream's binary tests/fst/*.fst. Here text-mode reads that do not choose
an error handler use 'surrogateescape': valid UTF-8 decodes exactly as before, and other bytes
decode losslessly, so identical files still compare equal. Nothing else changes.

Usage, from the repository root:
    python3 verus_fixed/tools/run_detect_changes.py code_change_detection/detect_changes.py src verus_fixed
(any further arguments, such as --template or --report, are passed on to the script)."""
import builtins, runpy, sys

_open = builtins.open

def _open_tolerant(file, mode='r', buffering=-1, encoding=None, errors=None, newline=None,
                   closefd=True, opener=None):
    if 'b' not in mode and not any(c in mode for c in 'wax+') and errors is None:
        errors = 'surrogateescape'
    return _open(file, mode, buffering, encoding, errors, newline, closefd, opener)

builtins.open = _open_tolerant
script = sys.argv[1]
sys.argv = [script] + sys.argv[2:]
runpy.run_path(script, run_name='__main__')
