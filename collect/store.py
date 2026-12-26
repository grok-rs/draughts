R=np.dtype([("white","<u4"),("black","<u4"),("kings","<u4"),("score","<i2"),("result","i1"),("visited","u1")])
try: import zstandard as Z
except ImportError: subprocess.run([sys.executable,'-m','pip','install','-q','zstandard'],check=True); import zstandard as Z
def order(r): return r[np.lexsort((r['visited'],r['result'],r['score'],r['kings'],r['black'],r['white']))]
def pack(r,level=9): return Z.ZstdCompressor(level=level,threads=4).compress(order(r).view(np.uint8).reshape(len(r),16).T.tobytes())
def unpack(c): return np.ascontiguousarray(np.frombuffer(Z.ZstdDecompressor().decompress(c),np.uint8).reshape(16,-1).T).view(R).reshape(-1)
def once(r,seen=np.zeros(0,np.uint64)):
    """Every board once, and none of `seen`; also the numbers of these boards, for the next call."""
    key=(r['white']|r['black'].astype(np.uint64)<<np.uint64(32))*np.uint64(0x9E3779B97F4A7C15)^r['kings'].astype(np.uint64)*np.uint64(0xD6E8FEB86659FD93); k,i=np.unique(key,return_index=True); new=~np.isin(k,seen,assume_unique=True); return r[i[new]],np.concatenate([seen,k[new]])
def solved(r):
    """Whether these can be boards of 2 to 6 pieces with the result of the tables, and as score how near it is: 300 to 900, 0 for a draw."""
    w,b,k,s=r['white'],r['black'],r['kings'],r['score'].astype(int); n=np.unpackbits((w|b).view(np.uint8).reshape(-1,4),axis=1).sum(1); return len(r)>0 and not (w&b).any() and not (k&~(w|b)).any() and w.all() and b.all() and n.min()>=2 and n.max()<=6 and not r['visited'].any() and np.array_equal(np.sign(s),r['result']) and bool(np.isin(abs(s),[0,*range(300,901)]).all())
