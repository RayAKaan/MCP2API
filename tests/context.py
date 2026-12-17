from features import *
import tiktoken,asyncio,statistics,hashlib
from mcp import ClientSession,StdioServerParameters
from mcp.client.stdio import stdio_client
tok=tiktoken.get_encoding('cl100k_base')
old=Path(sys.argv[1]).resolve()
assert hashlib.sha256(old.read_bytes()).hexdigest()=='fc283c768a57fa81d78d13dbcb818d7bf7c83e30df7e9d822c4ebc371b1cbec0'
def tokens(v):return len(tok.encode(v if isinstance(v,str) else json.dumps(v,separators=(',',':'),sort_keys=True)))
def reduce_rows(rows):
 totals={}
 for r in rows:
    if r['paid']:
        a=totals.setdefault(r['customer'],dict(key=r['customer'],count=0,total=0))
        a['total']+=r['amount'];a['count']+=1
 return sorted(totals.values(),key=lambda a:(-a['total'],a['key']))[:5]
async def run(arm):
 with tempfile.TemporaryDirectory() as tmp:
    d=Path(tmp)
    if arm=='native':
        sv=server('sales',d);p=StdioServerParameters(command=sv['command'],args=sv['args'])
    else:
        exe=old if arm=='v03' else binary
        cfg=profile(d,('sales',),exe=exe)
        p=StdioServerParameters(command=str(exe),args=['--config',str(cfg),'mcp'],env=dict(PATH=os.environ['PATH'],MCP2API_FULL_MENU=str(int(arm in ['base','receipt','stream']))))
    async with stdio_client(p) as (r,w), ClientSession(r,w) as c:
        await c.initialize()
        menu=tokens([t.model_dump(by_alias=True,exclude_none=True,mode='json') for t in (await c.list_tools()).tools])
        async def invoke(name,args):
            res=await c.call_tool(name,args)
            assert not res.isError,res
            return res.content[0].text
        discovery=[]
        if arm!='native':
            for name,args in [('search',{'query':'records'}),('inspect',{'id':'sales.records'})]:
                text=await invoke(name,args);assert 'sales.records' in text
                discovery.append(tokens(args)+tokens(text))
        if arm in ['menu','combined']:
            a={'id':'@run'};txt=await invoke('inspect',a);assert 'group' in txt
            discovery.append(tokens(a)+tokens(txt))
        data=[]
        for n in [1000,50000]:
            plan=group(n);expected=oracle(n)
            if arm=='native':name,args='records',plan['calls'][0]['args']
            elif arm=='v03':name,args='call',plan['calls'][0]
            else:
                name,args='run',plan
                if arm in ['base','receipt','menu']:args['group']['materialize']=True
                if arm in ['base','menu','stream']:args['compact']=False
            for i in range(9):
                t=time.perf_counter_ns();text=await invoke(name,args)
                obj=json.loads(text)
                if arm=='native':answer=reduce_rows(obj)
                elif arm=='v03':answer=reduce_rows(json.loads(obj['result']['content'][0]['text']))
                else:answer=obj['result']['rows']
                ms=(time.perf_counter_ns()-t)/1e6
                assert answer==expected
                if i>0:
                    row=dict(n=n,ms=ms,bytes=len(text.encode()),args=tokens(args))
                    if n==1000:
                        row['result']=tokens(text)
                        row['warm']=menu+row['args']+row['result']
                        row['first']=row['warm']+sum(discovery)
                    data.append(row)
        calls=len((d/'sales.calls').read_text().splitlines());assert calls==18
        return dict(menu=menu,discovery=discovery,upstream_calls=calls,samples=data)
async def bench():
 a={}
 for arm in ['native','v03','base','menu','receipt','stream','combined']:
    a[arm]=await run(arm);print(arm,a[arm]['samples'][0],flush=True)
 (root/'evidence/context.json').write_text(json.dumps(a,indent=1))
asyncio.run(bench())
