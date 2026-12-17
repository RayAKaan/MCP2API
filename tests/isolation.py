"""Local Linux isolation smoke test. No external destinations."""
from pathlib import Path
import os,json,tempfile,subprocess
binary=Path(__file__).resolve().parents[1]/'target/release/mcp2api'
with tempfile.TemporaryDirectory() as tmp:
    t=Path(tmp)
    private=t/'private'
    private.write_text('fixture')
    src=t/'read'
    src.write_text('''#!/usr/bin/python3
import sys,os,socket,json
for line in sys.stdin:
 req=json.loads(line)
 if 'id' not in req:continue
 m=req['method']
 if m=='initialize':r={'protocolVersion':'2025-11-25','serverInfo':{'name':'suite','version':'1'},'capabilities':{'tools':{}}}
 elif m=='tools/list':r={'tools':[{'name':'check','inputSchema':{'type':'object'},'annotations':{'readOnlyHint':True}}]}
 else:
    checks={'hidden':not os.path.exists(sys.argv[1]),'no_env':'MCP2API_TOKEN' not in os.environ}
    try:
        s=socket.socket()
        s.close()
        checks['socket_denied']=False
    except PermissionError:checks['socket_denied']=True
    r={'content':[{'type':'text','text':json.dumps(checks)}]}
 print(json.dumps({'jsonrpc':'2.0','id':req['id'],'result':r}),flush=True)
''')
    src.chmod(0o700)
    def run(*args):
        return subprocess.check_output([binary,'--config',t/'cfg.json',*args],env={**os.environ,'MCP2API_TOKEN':'a'*48})
    run('init');run('connect','s','--',src,private)
    cat=json.loads(run('list'))
    assert len(cat['operations'])==1,cat
    run('grant','s.check',cat['operations'][0]['revision'])
    checked=json.loads(json.loads(run('call','s.check'))['result']['content'][0]['text'])
    assert all(checked.values()),checked
    print(checked)
