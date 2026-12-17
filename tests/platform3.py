import time,sys,json,subprocess,os,tempfile,secrets
from pathlib import Path
import httpx
root=Path(__file__).resolve().parents[1];binary=root/'target/release/mcp2api'
def server(n,d,count=1):return dict(command=sys.executable,args=[str(root/'tests/labserver.py'),n,str(d),str(count)],trusted_local=True)
def cli(cfg,*args,exe=binary):
    v=subprocess.check_output([exe,'--config',cfg,*args],text=True)
    return json.loads(v) if v else None
def profile(d,names=('sales','feedback'),count=1,exe=binary):
    cfg=d/'config.json'
    a=dict(servers={n:server(n,d,count) for n in names})
    cfg.write_text(json.dumps(a));ops=cli(cfg,'list',exe=exe)['operations']
    assert len(ops)==len(names)*count,len(ops)
    a['grants']={r['id']:r['revision'] for r in ops}
    cfg.write_text(json.dumps(a));return cfg
def call(n='sales',case='tiny',**args):return dict(id=n+'.records',args=dict(case=case,**args))
class Service:
    def __init__(self,cfg,port=18356,group=False,exe=binary):
        token=secrets.token_hex(24)
        self.p=subprocess.Popen([exe,'--config',cfg,'serve','--port',str(port)],env={**os.environ,'MCP2API_TOKEN':token,'MCP2API_JOURNAL':'group' if group else 'standard'})
        self.h=httpx.Client(base_url=f'http://127.0.0.1:{port}/v1/',headers={'Authorization':'Bearer '+token},trust_env=False,timeout=40)
        for _ in range(300):
            try:self.h.get('tools').raise_for_status();return
            except httpx.ConnectError:time.sleep(.05)
        raise RuntimeError('startup timeout')
    def close(self):self.p.kill();self.p.wait();self.h.close()
    def __enter__(self):return self
    def __exit__(self,*a):self.close()
    def run(self,**plan):
        resp=self.h.post('run',json=plan)
        assert resp.status_code==200,resp.text[:300]
        return resp.json()
    def wait(self,x,want):
        for _ in range(400):
            state=self.run(mode='status',execution=x)
            if state['state'] in want:return state
            time.sleep(.025)
        raise AssertionError(state)
