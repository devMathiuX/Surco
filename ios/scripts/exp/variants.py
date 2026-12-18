"""Variantes del m4a fragmentado para ver cuál hace arrancar antes a AVPlayer."""
import struct, sys
src, out = sys.argv[1], sys.argv[2]
d = bytearray(open(src, 'rb').read())

def boxes(buf, off, end):
    while off < end:
        size, typ = struct.unpack('>I4s', buf[off:off+8])
        yield typ.decode(), off, size
        off += size

top = list(boxes(d, 0, len(d)))
moov = next(b for b in top if b[0] == 'moov')
mvhd_off = moov[1] + 8
ts, dur = struct.unpack('>II', d[mvhd_off+20:mvhd_off+28])
sidx = next(b for b in top if b[0] == 'sidx')
so = sidx[1]
sver = d[so+8]
sts = struct.unpack('>I', d[so+16:so+20])[0]
p = so + (28 if sver == 0 else 36)
count = struct.unpack('>H', d[p+2:p+4])[0]
p += 4
total = 0
for _ in range(count):
    total += struct.unpack('>I', d[p+4:p+8])[0]
    p += 12
if dur == 0:
    dur = total * ts // sts
inner = list(boxes(d, moov[1]+8, moov[1]+moov[2]))
mvex = next(b for b in inner if b[0] == 'mvex')

def with_mehd(buf):
    mehd = struct.pack('>I4sII', 16, b'mehd', 0, dur)
    pos = mvex[1] + mvex[2]
    b = bytearray(buf[:pos] + mehd + buf[pos:])
    struct.pack_into('>I', b, mvex[1], mvex[2] + 16)
    struct.pack_into('>I', b, moov[1], moov[2] + 16)
    return b

def with_mfra(buf):
    entries = []
    for typ, off, size in boxes(buf, 0, len(buf)):
        if typ == 'moof':
            i = buf.find(b'tfdt', off)
            ver = buf[i+4]
            t = struct.unpack('>Q', buf[i+8:i+16])[0] if ver == 1 else struct.unpack('>I', buf[i+8:i+12])[0]
            entries.append((t, off))
    body = b''.join(struct.pack('>QQBBB', t, o, 1, 1, 1) for t, o in entries)
    tfra = struct.pack('>I4sIIII', 24 + len(body), b'tfra', 1 << 24, 1, 0, len(entries)) + body
    mfro_size = 16
    mfra = struct.pack('>I4s', 8 + len(tfra) + mfro_size, b'mfra') + tfra
    mfra += struct.pack('>I4sII', 16, b'mfro', 0, len(mfra) + mfro_size)
    return bytearray(buf + mfra)

for name, f in [('mehd', with_mehd), ('mfra', with_mfra), ('ambos', lambda b: with_mfra(with_mehd(b)))]:
    open(f'{out}/fake-{name}.m4a', 'wb').write(f(d))
print('mvhd', ts, dur)
