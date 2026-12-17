from platform3 import *
import asyncio,random,statistics,tiktoken,hashlib
from mcp import ClientSession,StdioServerParameters
from mcp.client.stdio import stdio_client
from contextlib import AsyncExitStack
old=Path(sys.argv[1]).resolve()
assert hashlib.sha256(old.read_bytes()).hexdigest()=='fc283c768a57fa81d78d13dbcb818d7bf7c83e30df7e9d822c4ebc371b1cbec0'
tok=tiktoken.get_encoding('cl100k_base')
async def bench(d):
 async with AsyncExitStack() as stack:
    sessions={};data={};rng=random.Random(344)
    for n,exe in [('sales',None),('feedback',None),('v03',old),('v04',binary)]:
        path=d/n;path.mkdir()
        if exe:
            cfg=profile(path,exe=exe)
            p=StdioServerParameters(command=str(exe),args=['--config',str(cfg),'mcp'])
        else:
            sv=server(n,path);p=StdioServerParameters(command=sv['command'],args=sv['args'])
        r,w=await stack.enter_async_context(stdio_client(p));c=await stack.enter_async_context(ClientSession(r,w));await c.initialize();sessions[n]=c
    plan=dict(calls=[call(n,n,delay=10) for n in ['sales','feedback']],join=['sku','sku'],combine={'expect':5},compact=True)
    plan['calls'][0]['view']=dict(expect=8,unique='sku',sort='decline',descending=True,limit=5)
    async def read(n,a):
        v=await sessions[n].call_tool('records',a);assert not v.isError
        return v.content[0].text
    expected=None
    for i in range(32):
        arms=['native','v03','v04','serial'];rng.shuffle(arms)
        for arm in arms:
            t=time.perf_counter_ns()
            if arm=='native':
                raw=await asyncio.gather(*(read(k['args']['case'],k['args']) for k in plan['calls']))
                a,b=map(json.loads,raw);idx={x['sku']:x for x in b}
                rows=[dict(left=r,right=idx[r['sku']]) for r in sorted(a,key=lambda r:-r['decline'])[:5]]
            else:
                res=await sessions['v04' if arm=='serial' else arm].call_tool('run',dict(**plan,serial=arm=='serial'))
                assert not res.isError,str(res)[:150]
                raw=[res.content[0].text];rows=json.loads(raw[0])['result']['rows']
            ms=(time.perf_counter_ns()-t)/1e6
            assert [r['left']['decline'] for r in rows]==[15,14,11,9,7] and all(r['left']['sku']==r['right']['sku'] for r in rows)
            if expected is None:expected=rows
            assert rows==expected
            if i>=2:data.setdefault(arm,[]).append(dict(ms=ms,result_tokens=sum(len(tok.encode(x)) for x in raw)))
    for arm,values in data.items():print(arm,statistics.median(x['ms'] for x in values),statistics.median(x['result_tokens'] for x in values))
    assert sum(len(x.read_text().splitlines()) for x in d.rglob('*.calls'))==256
    (root/'evidence/cross.json').write_text(json.dumps(data,indent=1))
with tempfile.TemporaryDirectory() as tmp:asyncio.run(bench(Path(tmp)))
