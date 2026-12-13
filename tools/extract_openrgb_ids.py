"""Extract hardware identifiers only. Run with Python 3.10+ and an OpenRGB source directory."""
import argparse
from pathlib import Path
import json
import re

DEFAULT = Path(r"F:\Projects\OpenRGB-master")
OUT = Path(__file__).resolve().parents[1] / "crates/devices/src/generated_ids.rs"
MACRO = re.compile(r"^\s*REGISTER_(I2C_PCI|I2C|HID)_DETECTOR(_\w+)?\s*\((.*?)\)\s*;", re.M | re.S)
CONST = re.compile(r'^\s*(?:#\s*define\s+|(?:(?:static|const|constexpr|uint16_t|uint8_t|unsigned|int|short|char|inline)\s+)*)(\w+)(?:\s*=\s*|\s+)(0[xX][a-fA-F\d]+|\d+|[A-Z_]\w*|"[^"]*")', re.M)
BASE = {"HID_PID_ANY": "-1", "HID_VID_ANY": "-1", "HID_API_BUS_USB": "1",
        "HID_API_BUS_BLUETOOTH": "2", "HID_INTERFACE_ANY": "-1",
        "HID_USAGE_PAGE_ANY": "-1", "HID_USAGE_ANY": "-1"}


def source(path):
    s = path.read_text(encoding="utf-8-sig", errors="replace").replace("\\\n", " ")
    return re.sub(r'/\*.*?\*/|//[^\n]*', '', s, flags=re.S)


def constants(text):
    return dict(CONST.findall(text))


def resolve(token, env):
    seen = set()
    while token in env and token not in seen:
        seen.add(token)
        token = env[token]
    return token


def numeric(token, env):
    token = resolve(token, env)
    if not re.fullmatch(r"-?(?:0[xX][a-fA-F\d]+|\d+)", token):
        raise ValueError(token)
    return int(token, 16 if 'x' in token.lower() else 10)


def quoted(s):
    return json.dumps(s, ensure_ascii=False)


def extract(root):
    ctrl = root / "Controllers"
    pci = constants(source(root / "pci_ids/pci_ids.h"))
    headers = {p.name: p for p in sorted(ctrl.rglob("*.h"))}
    cache = {}

    def includes(text, seen):
        result = {}
        for name in re.findall(r'#\s*include\s*["<]([^">]+)[">]', text):
            p = headers.get(Path(name).name)
            if not p or p in seen:
                continue
            seen.add(p)
            if p not in cache:
                cache[p] = source(p)
            result.update(includes(cache[p], seen))
            result.update(constants(cache[p]))
        return result

    tables = {"PCI": [], "HID": [], "I2C": []}
    errors = []
    for file in sorted(ctrl.rglob("*Detect.cpp")):
        text = source(file)
        if "REGISTER_" not in text:
            continue
        env = BASE | pci | includes(text, set()) | constants(text)
        for family, variant, arguments in MACRO.findall(text):
            fields = [s.strip() for s in re.split(r',(?=(?:[^"]*"[^"]*")*[^"]*$)', arguments)]
            label, detector, *args = fields
            label = resolve(label, env).strip('"')
            try:
                values = [numeric(v, env) for v in args]
                if family == 'I2C_PCI':
                    vendor, device, sub, board, addr = values
                    tables['PCI'].append((vendor, device, sub, board, addr, detector, label))
                elif family == 'HID':
                    if variant == '_PU_ONLY':
                        values = [-1, -1] + values
                        variant = '_PU'
                    vid, pid, *filters = values
                    cond = dict(zip(variant.lstrip('_'), filters, strict=True))
                    tables['HID'].append((vid, pid, *(cond.get(k, -1) for k in "IBPU"), detector, label))
                else:
                    tables['I2C'].append((detector, label))
            except ValueError as exc:
                errors.append((file.name, str(exc)))
    if errors:
        raise SystemExit(f"{len(errors)} unresolved registrations: {sorted(set(errors))[:60]}")
    return tables


def generate(tables):
    lines = ["// Generated hardware facts from OpenRGB (GPL-2.0-or-later).",
             "// Regenerate with tools/extract_openrgb_ids.py. HID -1 denotes a wildcard.",
             "pub type PciId = (u16, u16, u16, u16, u8, &'static str, &'static str);",
             "pub type HidId = (i32, i32, i32, i32, i32, i32, &'static str, &'static str);"]
    types = {"PCI": "PciId", "HID": "HidId", "I2C": "(&str, &str)"}
    for table, rows in tables.items():
        if not rows:
            raise SystemExit(f"Empty {table} catalog")
        lines += ["#[rustfmt::skip]", f"pub static {table}: &[{types[table]}] = &["]
        for row in sorted(rows):
            fields = [quoted(v) if isinstance(v, str) else '-1' if v == -1 else f'0x{v:04x}' for v in row]
            lines.append("    (" + ", ".join(fields) + "),")
        lines.append("];")
        print(f"{table}: {len(rows)} registrations, {len(set(r[:-1] for r in rows))} distinct bindings")
    return "\n".join(lines) + "\n"


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("root", nargs="?", type=Path, default=DEFAULT)
    parser.add_argument("--check", action="store_true")
    args = parser.parse_args()
    rendered = generate(extract(args.root))
    if args.check:
        if rendered != OUT.read_text(encoding="utf8"):
            raise SystemExit("Stale catalog")
    else:
        OUT.write_text(rendered, encoding="utf8", newline="\n")
