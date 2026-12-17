"""Independent wire fixture. Uses the standard library, no MCP SDK."""
import sys,os,json,time,tempfile,subprocess,threading
from http.server import BaseHTTPRequestHandler,ThreadingHTTPServer
from pathlib import Path
root=Path(__file__).resolve().parents[1]
binary=root/'target/release/mcp2api'
NEW='2026-07-28'
OLD='2025-11-25'
def reply(request,log):
 m=request['method'];p=request.get('params',{})
 with open(log,'a') as f:print(m,p.get('name',''),p.get('_meta',{}).get('io.modelcontextprotocol/protocolVersion',''),file=f)
 caps={'tools':{},'resources':{},'prompts':{}}
 server={'name':'wire','version':'1'}
 if 'id' not in request:return None
 if m=='server/discover':r=dict(supportedVersions=[NEW],capabilities=caps,ttlMs=0,cacheScope='private',_meta={'io.modelcontextprotocol/serverInfo':server})
 elif m=='initialize':r=dict(protocolVersion=OLD,capabilities=caps,serverInfo=server)
 elif m=='tools/list':
    ts=[]
    for n,ann in [('read',{'readOnlyHint':True}),('write',{'readOnlyHint':False}),('unknown',{}),('contradiction',{'readOnlyHint':True,'destructiveHint':True})]:
        ts.append(dict(name=n,description='Lookup record',annotations=ann,inputSchema={'type':'object','$defs':{'arg':{'type':'integer','minimum':1}},'properties':{'n':{'$ref':'#/$defs/arg'}},'required':['n'],'additionalProperties':False}))
    if p.get('cursor'):r={'tools':ts[0:1]}
    else:r={'tools':ts[1:],'nextCursor':'last'}
 elif m=='resources/list':r={'resources':[{'uri':'docs://readme','name':'Guide'}]}
 elif m=='prompts/list':r={'prompts':[{'name':'help','arguments':[{'name':'topic','required':True}]}]}
 elif m=='resources/read':
    assert p['uri']=='docs://readme'
    r={'contents':[{'uri':p['uri'],'text':'readme'}]}
 elif m=='prompts/get':r={'messages':[{'role':'user','content':{'type':'text','text':p['arguments']['topic']}}]}
 elif m=='tools/call':
    if p['arguments']['n']==7:time.sleep(1.2)
    r={'content':[{'type':'text','text':str(p['arguments']['n'])}],'structuredContent':{'value':p['arguments']['n']}}
 else:raise ValueError(m)
 if m!='initialize':r['resultType']='complete'
 return dict(jsonrpc='2.0',id=request['id'],result=r)
if __name__=='__main__' and len(sys.argv)>1:
 for line in sys.stdin:
    msg=reply(json.loads(line),sys.argv[1])
    if msg:print(json.dumps(msg),flush=True)
 sys.exit()
def matrix(transport,version):
 with tempfile.TemporaryDirectory() as tmp:
    cfg=Path(tmp)/'config.json';log=Path(tmp)/'rpc.log'
    class Handler(BaseHTTPRequestHandler):
        def log_message(self,*args):pass
        def do_POST(self):
            req=json.loads(self.rfile.read(int(self.headers['Content-length'])))
            obj=reply(req,log)
            self.send_response(200 if obj else 202)
            self.send_header('content-type','application/json');self.end_headers()
            if obj:self.wfile.write(json.dumps(obj).encode())
        def do_GET(self):self.send_error(405)
    srv=ThreadingHTTPServer(('127.0.0.1',0),Handler)
    threading.Thread(target=srv.serve_forever,daemon=True).start()
    try:
        conf=dict(discover=version==NEW)
        if transport=='stdio':conf.update(command=sys.executable,args=[__file__,str(log)],trusted_local=True)
        else:conf.update(url=f'http://127.0.0.1:{srv.server_port}/mcp')
        state={'servers':{'s':conf},'grants':{}}
        cfg.write_text(json.dumps(state))
        def cli(*args,ok=True):
            p=subprocess.run([binary,'--config',cfg,*args],capture_output=True,text=True,timeout=20)
            assert (p.returncode==0)==ok,(args,p.stdout,p.stderr)
            if ok and p.stdout:return json.loads(p.stdout)
        listing=cli('list')
        ops={v['id']:v for v in listing['operations']}
        assert len(ops)==6,(listing,log.read_text())
        state['grants']={k:v['revision'] for k,v in ops.items()}
        cfg.write_text(json.dumps(state))
        for name in ('write','unknown','contradiction'):
            cli('grant','s.'+name,ops['s.'+name]['revision'],ok=False)
            cli('call','s.'+name,'{"n":1}',ok=False)
        for bad in ['{"n":0}','{"n":"3"}','{"n":3,"extra":1}']:cli('call','s.read',bad,ok=False)
        assert 'tools/call' not in log.read_text()
        assert cli('call','s.read','{"n":3}')['result']['content'][0]['text']=='3'
        resource=next(s for s in ops if s.startswith('s.resource_'))
        assert cli('call',resource)['result']['structuredContent']['contents'][0]['text']=='readme'
        assert cli('call','s.prompt_help','{"topic":"test"}')['result']['structuredContent']['messages'][0]['content']['text']=='test'
        trace=log.read_text().splitlines()
        assert sum(t.startswith('tools/call') for t in trace)==1
        if version==NEW:
            assert trace[0].startswith('server/discover') and not any(x.startswith('initialize') for x in trace)
            assert any(x.startswith('tools/call') and NEW in x for x in trace),trace[-8:]
        else:assert trace[0].startswith('initialize')
        return dict(transport=transport,version=version,methods=sorted(set(x.split()[0] for x in trace)),refused_before_dispatch=6,allowed_tools_called=1)
    finally:srv.shutdown();srv.server_close()
if __name__=='__main__':
 results=[]
 for t in ['stdio','http']:
    for v in [OLD,NEW]:
        results.append(matrix(t,v));print(results[-1],flush=True)
 (root/'evidence/matrix.json').write_text(json.dumps(results,indent=2))
