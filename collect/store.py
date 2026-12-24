R=np.dtype([("white","<u4"),("black","<u4"),("kings","<u4"),("score","<i2"),("result","i1"),("visited","u1")])
try: import zstandard as Z
except ImportError: subprocess.run([sys.executable,'-m','pip','install','-q','zstandard'],check=True); import zstandard as Z
def order(r): return r[np.lexsort((r['visited'],r['result'],r['score'],r['kings'],r['black'],r['white']))]
def pack(r,level=9): return Z.ZstdCompressor(level=level,threads=4).compress(order(r).view(np.uint8).reshape(len(r),16).T.tobytes())
def unpack(c): return np.ascontiguousarray(np.frombuffer(Z.ZstdDecompressor().decompress(c),np.uint8).reshape(16,-1).T).view(R).reshape(-1)
