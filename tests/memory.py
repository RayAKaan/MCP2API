from features import *
import random
arms=[True,False]*4;random.Random(808).shuffle(arms);out=[]
with tempfile.TemporaryDirectory() as tmp:
 d=Path(tmp);cfg=profile(d,('sales',));plan=group(50000);want=oracle(50000)
 for m in arms:
    with Service(cfg,18383) as s:
        plan['group']['materialize']=m
        v=s.run(**plan)
        assert v['result']['rows']==want
        hwm=int(next(x for x in Path(f'/proc/{s.p.pid}/status').read_text().splitlines() if x.startswith('VmHWM')).split()[1])
        out.append(dict(materialize=m,peak_kib=hwm,metrics=v['receipt']['metrics'],source_bytes=v['receipt']['source_bytes']))
(root/'evidence/memory.json').write_text(json.dumps(out,indent=2))
