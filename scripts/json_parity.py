"""Black-box oracles for the JsonDoc integer contract (core #289)."""
import argparse
import json
from pathlib import Path
import subprocess
import tempfile

CASES = [
    ('{"v":0}', 0), ('{"v":-17}', -17),
    ('{"v":1e3}', 1000), ('{"v":12.300e+2}', 1230),
    ('{"v":12500E-2}', 125), ('{"v":-0.00e999999999999999999999}', 0),
    ('{"v":9007199254740991}', 9007199254740991),
    ('{"v":9007199254740993}', 9007199254740993),
    ('{"v":9223372036854775807}', 9223372036854775807),
    ('{"v":-9223372036854775808}', -9223372036854775808),
    ('{"v":-92233720368547758080e-1}', -9223372036854775808),
    (r'{"v":1,"\u0076":2}', 2),
    ('{"v":9223372036854775808}', None), ('{"v":-9223372036854775809}', None),
    ('{"v":1e9999999999999999999999}', None), ('{"v":1e-9999}', None),
    ('{"v":0.1}', None), ('{"v":1.00000000000000000001}', None),
    ('{"v":"42"}', None), ('{"v":null}', None), ('{}', None),
    ('{"v":01}', -99), ('{"v":1.}', -99), ('{"v":1e+}', -99),
]


def invoke(*cmd):
    p = subprocess.run(cmd, capture_output=True, text=True, timeout=90)
    print(cmd, p.returncode, p.stdout, p.stderr, flush=True)
    assert 'Sanitizer' not in p.stderr and 'runtime error:' not in p.stderr
    return p


def check(cli, folder, payload, expected, accessor='jdoc_int(doc, "v")'):
    src = folder / 'read.nk'
    native = folder / 'read'
    src.write_text('fn main() -> Int {\n    return match json_parse('
                   + json.dumps(payload, ensure_ascii=False) + ') {\n'
                   + '        JsonParseResult::JsonOk(doc) => ' + accessor + ',\n'
                   + '        JsonParseResult::JsonInvalid(_) => -99\n    }\n}\n')
    print(src.read_text(), flush=True)
    vm = invoke(cli, 'run', src)
    engines = [(vm, f'FINAL RESULT: Int({expected})')]
    if '_or' not in accessor:
        assert invoke(cli, 'build', '--native', '-o', native, src).returncode == 0
        engines.append((invoke(native), str(expected)))
    for p, oracle in engines:
        if expected is None:
            assert p.returncode > 0 and 'jdoc_int' in p.stderr
            if '_or' not in accessor:
                reason = {'{}': 'missing field', '{"v":null}': 'null',
                          '{"v":"42"}': 'wrong type'}.get(payload, 'expected an exact signed 64-bit integer')
                assert 'jdoc_int: ' + reason in p.stderr
        else:
            assert p.returncode == 0 and p.stdout.strip().endswith(oracle)
            if p is not vm:
                assert p.stdout.strip() == oracle


if __name__ == '__main__':
    args = argparse.ArgumentParser()
    args.add_argument('--compiler', default='target/debug/nokymac')
    cli = args.parse_args().compiler
    with tempfile.TemporaryDirectory() as work:
        for payload, expected in CASES:
            check(cli, Path(work), payload, expected)
        check(cli, Path(work), r'{"\uD83D\uDE80":8}', 8, 'jdoc_int(doc, "🚀")')
        check(cli, Path(work), r'{"\uD800":8}', -99)
        for payload, expected in [('{}', 8), ('{"v":null}', 8), ('{"v":0}', 0),
                                  ('{"v":1.5}', None), ('{"v":"1"}', None)]:
            check(cli, Path(work), payload, expected, 'jdoc_int_or(doc, "v", 8)')
