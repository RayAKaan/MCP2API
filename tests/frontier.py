"""Same MCP client and stdio for all routes. Run with path to an extracted 0.3 Linux binary."""
from platform3 import *
from contextlib import AsyncExitStack
from mcp import ClientSession,StdioServerParameters
from mcp.client.stdio import stdio_client
import random,statistics,asyncio,math
from hashlib import sha256
old=Path(sys.argv[1]).resolve()
assert sha256(old.read_bytes()).hexdigest()=='fc283c768a57fa81d78d13dbcb818d7bf7c83e30df7e9d822c4ebc371b1cbec0'
def stats(a):
    a=sorted(a)
    return [round(v,4) for v in (statistics.median(a),a[math.ceil(.95*len(a))-1],a[math.ceil(.99*len(a))-1])]
async def main():
 with tempfile.TemporaryDirectory() as tmp:
  async with AsyncExitStack() as stack:
    d=Path(tmp);sessions={};results={};cold={}
    for arm,exe in [('direct',None),('v03',old),('v04',binary),('group',binary)]:
        path=d/arm;path.mkdir()
        if exe:
            cfg=profile(path,('sales',),exe=exe)
            params=StdioServerParameters(command=str(exe),args=['--config',str(cfg),'mcp'],env=dict(PATH=os.environ['PATH'],MCP2API_JOURNAL='group' if arm=='group' else 'standard'))
        else:
            sv=server('sales',path);params=StdioServerParameters(command=sv['command'],args=sv['args'])
        t=time.perf_counter()
        r,w=await stack.enter_async_context(stdio_client(params))
        session=await stack.enter_async_context(ClientSession(r,w))
        await session.initialize()
        sessions[arm]=session
        cold[arm]=round((time.perf_counter()-t)*1000,3)
    async def run(arm,delay,size=0):
        c=call(case='payload' if size else 'tiny',size=size,delay=delay)
        name,args=('records',c['args']) if arm=='direct' else ('call',dict(**c,compact=False))
        if arm=='general':name,args='run',dict(calls=[c],serial=True,compact=False)
        t=time.perf_counter_ns()
        reply=await sessions['v04' if arm=='general' else arm].call_tool(name,args)
        assert not reply.isError,str(reply)[:200]
        text=reply.content[0].text
        if arm!='direct':
            env=json.loads(text);rec=env['receipt'];assert rec['ok']
            out=json.loads(env['result']['content'][0]['text'])
        else:out=json.loads(text);rec={}
        ms=(time.perf_counter_ns()-t)/1e6
        if size:assert len(out[0]['data'])==size
        else:assert out==[dict(id=42)]
        return ms,len(text.encode()),{**rec.get('metrics',{}),'terminal_us':rec.get('terminal_us')}
    rng=random.Random(30)
    for delay,n in [(0,100),(1,30),(10,20),(50,10),(200,5)]:
        arms=['direct','v03','v04','general','group'] if delay==0 else ['direct','v03','v04']
        data={a:[] for a in arms}
        for i in range(n+2):
            rng.shuffle(arms)
            for a in arms:
                v=await run(a,delay)
                if i>=2:data[a].append(v)
        for a,values in data.items():
            mm=stats([x[0] for x in values])
            results[f'{a}/{delay}ms']=dict(p50_p95_p99=mm,raw=values)
            print(a,delay,mm,flush=True)
    for size in (1024,65536,1048576):
        for a in ('direct','v03','v04'):
            values=[await run(a,0,size) for _ in range(3)]
            results[f'{a}/{size}B']=dict(p50_p95_p99=stats([x[0] for x in values]),raw=values)
    for k in (1,2,4,8,16,32):
        for a in ('direct','v03','v04','group'):
            t=time.perf_counter();data=[]
            for _ in range(max(2,32//k)):data+=await asyncio.gather(*(run(a,1) for _ in range(k)))
            rate=len(data)/(time.perf_counter()-t)
            results[f'{a}/parallel{k}']=dict(p50_p95_p99=stats([x[0] for x in data]),raw=data,throughput=rate)
            print('concurrency',k,a,round(rate,1),flush=True)
    (root/'evidence/frontier.json').write_text(json.dumps(dict(initialize_ms=cold,results=results),indent=1))
asyncio.run(main())
