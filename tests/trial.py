"""Integration driver only. No Python in the gateway."""
import json,time,os,sys,subprocess,tempfile,secrets,asyncio
from pathlib import Path
import httpx
from mcp import ClientSession,StdioServerParameters
from mcp.client.stdio import stdio_client
os.chdir(Path(__file__).resolve().parent)
bin=Path('../target/release/mcp2api').resolve()
def pack(v):return json.dumps(v,sort_keys=True,separators=(',',':'))
def cmd(*a):return subprocess.check_output([bin,'--config',cfg,*a],text=True)
def call(case,n='issues',**opts):return dict(id=n+'.records',args=dict(case=case),**opts)
top=call('top',view=dict(sort='score',descending=True,expect=10000,limit=5))
join=dict(calls=[call('join','chat',view={'range':['utc',395200,1000000],'distinct':'ref'}),call('join',view={'filter':['open',True]})],join=['ref','url'])
def flatten(rows):return [dict(**r['right'],message=r['left']['id'],utc=r['left']['utc']) for r in rows]
expected={'small':[{'id':42}],'top':[dict(id=i,score=99) for i in [99,199,299,399,499]],'join':[dict(repo=r,n=n,url=f'https://example.invalid/{r}/issues/{n}',open=True,message=m,utc=t) for r,n,m,t in [('a',42,0,1000000),('b',2,3,395200)]]}
async def stdio():
 async with stdio_client(StdioServerParameters(command=str(bin),args=['--config',str(cfg),'mcp'])) as (r,w),ClientSession(r,w) as c:
    await c.initialize()
    assert {t.name for t in (await c.list_tools()).tools}=={'search','call','run','inspect'}
    for name,arg in [('search',dict(query='records')),('inspect',dict(id='issues.records')),('call',top),('run',join)]:
        res=await c.call_tool(name,arg)
        assert not res.isError,res
        data=json.loads(res.content[0].text)
        if name=='call':assert data['result']['rows']==expected['top']
        if name=='run':assert flatten(data['result']['rows'])==expected['join']
    res=await c.call_tool('run',dict(mode='preview',**join))
    assert not res.isError and json.loads(res.content[0].text)['strategy']=='join'
    print('MCP stdio discovery and all four methods passed',flush=True)
def check():
 assert httpx.get(base+'/v1/tools',trust_env=False).status_code==401
 assert h.get('/v1/tools',headers={'Origin':'https://example.invalid'}).status_code==401
 assert h.get('/v1/tools',headers={'Host':'invalid'}).status_code==401
 assert h.get('/v1/tools').json()['operations']==[]
 for x in ops:cmd('grant',x['id'],x['revision'])
 assert len(h.get('/v1/tools').json()['operations'])==2
 paths=h.get('/openapi.json').json()['paths']
 assert len(paths)==2
 for path in paths:
    result=h.post(path,json={'case':'mixed'}).json()['result']
    assert result['structuredContent']=={'proof':42} and result['content'][0]['text']=='summary'
 for payload in [call('error'),call('small',revision='stale'),dict(id='issues.records',args={}),call('small',view={'expect':2}),call('small',view={'bogus':True})]:
    res=h.post('/v1/call',json=payload)
    assert res.status_code==422,res
 pages={'calls':[call('page'+str(i)) for i in range(20)],'combine':{**top['view'],'unique':'id'}}
 res=h.post('/v1/run',json=pages).json()
 assert res['result']['rows']==expected['top'],res
 pages['calls'][1]=pages['calls'][0]
 assert h.post('/v1/run',json=pages).status_code==422
 pages['calls'][1]=call('error')
 assert h.post('/v1/run',json=pages).status_code==422
 cmd('revoke','issues.records')
 assert h.post('/v1/call',json=top).status_code==422
 assert h.post('/v1/run',json=join).status_code==422
 x=next(x for x in ops if x['id']=='issues.records')
 cmd('grant',x['id'],x['revision'])
 assert 'page0' not in cmd('logs')
 assert json.loads(cmd('call','issues.records','{"case":"top"}','--view',pack(top['view'])))['result']['rows']==expected['top']
 print('HTTP, generated API, CLI, revocation, pagination, audit, schema and error checks passed',flush=True)
 sys.path.insert(0,str(Path('../sdk').resolve()))
 from mcp2api import MCP2API
 client=MCP2API(key,18344)
 assert len(client.list()['operations'])==2
 assert client.inspect('issues.records')['id']=='issues.records'
 assert client.search('records')['matches']==2
 assert client.call('issues.records',{'case':'mixed'})['result']['structuredContent']['proof']==42
 assert client.run([call('small')],combine={'aggregate':'count'})['result']['value']==1
 assert client.preview([call('small')])['strategy']=='direct'
 assert client.receipt(client.call('issues.records',{'case':'small'},compact=True)['receipt'])['state']=='complete'
 job=client.start([call('small')])['execution']
 for _ in range(100):
    if client.status(job)['complete']:break
    time.sleep(.02)
 assert client.result(job)['result']==client.part(job,0)
 print('Python client passed',flush=True)
 subprocess.run(['node','client.mjs'],env={**os.environ,'MCP2API_TOKEN':key},check=True)
 asyncio.run(stdio())
with tempfile.TemporaryDirectory() as tmp:
 cfg=Path(tmp)/'config.json'
 cmd('init')
 for n in ['issues','chat']:cmd('connect',n,'--trusted-local','--',sys.executable,str(Path('fixture.py').resolve()),n)
 ops=json.loads(cmd('list'))['operations']
 assert len(ops)==2
 key=secrets.token_hex(24)
 base='http://127.0.0.1:18344'
 p=subprocess.Popen([bin,'--config',cfg,'serve','--port','18344'],env={**os.environ,'MCP2API_TOKEN':key})
 try:
    with httpx.Client(base_url=base,trust_env=False,headers={'Authorization':'Bearer '+key},timeout=40) as h:
        for _ in range(180):
            try:h.get('/v1/tools').raise_for_status();break
            except httpx.ConnectError:time.sleep(.1)
        check()
 finally:
    p.terminate();p.wait()
