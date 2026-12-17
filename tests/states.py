"""Interrupt a synthetic server and examine the on-disk receipt pairs."""
from pathlib import Path
import json,sys,os,subprocess,tempfile,time
from matrix import binary,reply
if len(sys.argv)>1:
    for line in sys.stdin:
        req=json.loads(line)
        result=reply(req,sys.argv[1])
        if req['method']=='tools/call' and req['params']['arguments']['n']==9:
            os._exit(12)
        if result: print(json.dumps(result),flush=True)
    sys.exit()
with tempfile.TemporaryDirectory() as d:
    cfg=Path(d)/'state.json'
    log=Path(d)/'seen'
    journal=cfg.with_suffix('.receipts.jsonl')
    cfg.write_text(json.dumps({'servers':{'s':{'trusted_local':True,'command':sys.executable,'args':[str(Path(__file__).resolve()),str(log)]}}}))
    def cmd(*args):return [binary,'--config',cfg,*args]
    ops=json.loads(subprocess.check_output(cmd('list')))['operations']
    revision=next(x['revision'] for x in ops if x['id']=='s.read')
    subprocess.check_call(cmd('grant','s.read',revision))
    rows=[]
    for n,expected,started,returned in [(0,'refused',0,0),(1,'result_withheld',1,1),(9,'outcome_unknown',1,0),(3,'complete',1,1)]:
        args=cmd('call','s.read',json.dumps({'n':n}))
        if n==1:args+=['--view','{"expect":999}']
        p=subprocess.run(args,capture_output=True,timeout=35)
        assert (p.returncode==0)==(expected=='complete'),p
        pending,end=map(json.loads,journal.read_text().splitlines()[-2:])
        assert pending['state']=='pending' and pending['id']==end['id']
        assert (end['state'],end['attempted'],end['returned'])==(expected,started,returned),end
        rows.extend([pending,end])
    assert log.read_text().count('tools/call')==3
    # Stop the owner process during an admitted slow read.
    p=subprocess.Popen(cmd('call','s.read','{"n":7}'),stdout=subprocess.DEVNULL)
    for _ in range(400):
        if log.read_text().count('tools/call')==4:break
        time.sleep(.01)
    assert log.read_text().count('tools/call')==4
    p.kill();p.wait()
    last=json.loads(journal.read_text().splitlines()[-1])
    assert last['state']=='pending'
    rows.append(last)
    subprocess.check_call(cmd('revoke','s.read'),timeout=8)
    (Path(__file__).resolve().parents[1]/'evidence/states.json').write_text(json.dumps(rows,indent=2))
    print('All four terminal states verified, interruption leaves pending, policy lock released')
