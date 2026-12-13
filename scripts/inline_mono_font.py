#!/usr/bin/env python3
"""Writes JetBrains Mono Inline: copies of the bundled JetBrains Mono files that draw at 86% of the
size asked for (unitsPerEm 1000 -> 1163) under the family name "JetBrains Mono Inline". gpui shapes a
line at one size, so inline code beside Inter gets its smaller size from the face itself
(`inline_mono` in crates/inkuno-ui/src/assets.rs). Standard library only. Run from the repository
root after changing the JetBrains Mono files:

    python3 scripts/inline_mono_font.py
"""
import struct
from pathlib import Path

SCALE = 0.86
FONTS = Path(__file__).resolve().parent.parent / 'crates/inkuno-ui/assets/fonts'
CUTS = ['JetBrainsMono[wght]', 'JetBrainsMono-Italic[wght]', 'JetBrainsMono-Bold', 'JetBrainsMono-BoldItalic']


def inline(src, dst):
    data = src.read_bytes()
    sfnt, num = struct.unpack('>IH', data[:6])
    tables = {}
    order = []
    for i in range(num):
        tag, _, off, ln = struct.unpack('>4sIII', data[12 + 16 * i: 28 + 16 * i])
        tables[tag] = bytearray(data[off:off + ln])
        order.append(tag)

    # head: unitsPerEm (offset 18), checkSumAdjustment (offset 8) zeroed for now.
    head = tables[b'head']
    upm = struct.unpack('>H', head[18:20])[0]
    new_upm = round(upm / SCALE)
    head[18:20] = struct.pack('>H', new_upm)
    head[8:12] = b'\0\0\0\0'

    # name: rename the family in every record that carries it.
    name = tables[b'name']
    fmt, count, store = struct.unpack('>HHH', name[:6])
    assert fmt == 0, 'only name format 0'
    records = []
    for i in range(count):
        pid, eid, lid, nid, ln, off = struct.unpack('>HHHHHH', name[6 + 12 * i: 18 + 12 * i])
        raw = bytes(name[store + off: store + off + ln])
        if pid == 3 or pid == 0:
            text = raw.decode('utf-16-be')
            enc = lambda s: s.encode('utf-16-be')
        else:
            text = raw.decode('mac_roman')
            enc = lambda s: s.encode('mac_roman')
        if nid in (1, 3, 4, 6, 16, 18, 21, 25):
            text = text.replace('JetBrainsMono', 'JetBrainsMonoInline').replace('JetBrains Mono', 'JetBrains Mono Inline')
        records.append((pid, eid, lid, nid, enc(text)))
    blob = bytearray()
    recs = bytearray()
    for pid, eid, lid, nid, raw in records:
        recs += struct.pack('>HHHHHH', pid, eid, lid, nid, len(raw), len(blob))
        blob += raw
    tables[b'name'] = bytearray(struct.pack('>HHH', 0, len(records), 6 + len(recs)) + recs + blob)

    def checksum(b):
        b = bytes(b) + b'\0' * (-len(b) % 4)
        return sum(struct.unpack('>%dI' % (len(b) // 4), b)) & 0xFFFFFFFF

    tags = sorted(tables)
    n = len(tags)
    es = max(k for k in range(16) if 2 ** k <= n)
    search = 16 * 2 ** es
    out = bytearray(struct.pack('>IHHHH', sfnt, n, search, es, n * 16 - search))
    offset = 12 + 16 * n
    body = bytearray()
    for tag in tags:
        t = bytes(tables[tag])
        out += struct.pack('>4sIII', tag, checksum(t), offset + len(body), len(t))
        body += t + b'\0' * (-len(t) % 4)
    out += body
    adj = (0xB1B0AFBA - checksum(out)) & 0xFFFFFFFF
    hoff = 12 + 16 * n + sum(len(bytes(tables[t])) + (-len(tables[t]) % 4) for t in tags[:tags.index(b'head')])
    out[hoff + 8: hoff + 12] = struct.pack('>I', adj)
    dst.write_bytes(out)
    print(dst.name, upm, '->', new_upm)


if __name__ == '__main__':
    for cut in CUTS:
        inline(FONTS / f'{cut}.ttf', FONTS / f"{cut.replace('JetBrainsMono', 'JetBrainsMonoInline')}.ttf")
