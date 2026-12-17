"""Set the exact reader scope on a stopped, private, local service profile."""
import os,sys,json,stat,fcntl,tempfile
from pathlib import Path
path=Path(sys.argv[1]);ops=sys.argv[2:]
if not ops or path.resolve()!=path or path.name!='service.json':raise SystemExit('supply canonical service.json and operation IDs')
for item in (path,path.parent):
 s=item.stat()
 if s.st_uid!=os.getuid() or stat.S_IMODE(s.st_mode)&0o077:raise SystemExit('private profile and directory required')
with open(path.with_suffix('.policy.lock'),'a') as lock:
 fcntl.flock(lock,fcntl.LOCK_EX)
 cfg=json.loads(path.read_text())
 for op in ops:
    if op not in cfg['grants'] or op not in cfg['reviewed']:raise SystemExit('missing grant for '+op)
 cfg.setdefault('scopes',{})['reader']=sorted(set(ops))
 with tempfile.NamedTemporaryFile(mode='w',dir=path.parent,delete=False) as f:
    json.dump(cfg,f,indent=2);f.flush();os.fsync(f.fileno())
 os.replace(f.name,path)
 fd=os.open(path.parent,os.O_DIRECTORY)
 try:os.fsync(fd)
 finally:os.close(fd)
