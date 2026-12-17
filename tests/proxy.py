from features import *
import asyncio,signal,random,tiktoken
from mcp import ClientSession
from mcp.client.streamable_http import streamablehttp_client
tok=tiktoken.get_encoding('cl100k_base')
async def measure(d,key,s):
 async with streamablehttp_client('http://127.0.0.1:18222/mcp',headers={'Authorization':'Bearer '+key,'X-API-Key':key}) as (r,w,_),ClientSession(r,w) as c:
    await c.initialize()
    assert 'sales__records' in [x.name for x in (await c.list_tools()).tools]
    plan=group(1000);plan['compact']=True;target=oracle(1000);rng=random.Random(18)
    result={'mcpproxy_external':[],'gateway':[]}
    for i in range(32):
        arms=list(result);rng.shuffle(arms)
        for arm in arms:
            t=time.perf_counter_ns()
            if arm=='gateway':
                raw=s.h.post('run',json=plan).raise_for_status().content
                rows=json.loads(raw)['result']['rows']
            else:
                x=await c.call_tool('sales__records',plan['calls'][0]['args'])
                assert not x.isError,str(x)[:120]
                raw=x.content[0].text.encode()
                totals={}
                for row in json.loads(raw):
                    if row['paid']:
                        k=row['customer']
                        item=totals.setdefault(k,dict(key=k,total=0,count=0))
                        item['total']+=row['amount'];item['count']+=1
                rows=sorted(totals.values(),key=lambda a:(-a['total'],a['key']))[:5]
            ms=(time.perf_counter_ns()-t)/1e6
            assert rows==target
            if i>1:result[arm].append(dict(ms=ms,payload_bytes=len(raw),answer_tokens=len(tok.encode(json.dumps(rows,separators=(',',':'))))))
    assert len((d/'sales.calls').read_text().splitlines())==64
    (root/'evidence/proxy.json').write_text(json.dumps(result,indent=1))
with tempfile.TemporaryDirectory() as tmp:
 d=Path(tmp);cfg=profile(d,('sales',));key=secrets.token_hex(20);sv=server('sales',d);sv.pop('trusted_local')
 conf=dict(mcpServers=[dict(name='sales',trust_mode='auto',enabled=True,**sv)],routing_mode='direct',api_key=key,enable_telemetry=False)
 (d/'proxy.json').write_text(json.dumps(conf))
 p=subprocess.Popen(['mcpproxy','serve','-c',str(d/'proxy.json'),'-d',tmp,'--listen','127.0.0.1:18222','--disable-management','--require-mcp-auth','--tool-response-limit','1000000'],env={'PATH':os.environ['PATH'],'HOME':tmp},stdout=subprocess.DEVNULL,stderr=subprocess.DEVNULL,start_new_session=True)
 try:
    time.sleep(6);assert p.poll() is None
    with Service(cfg,18386) as s:asyncio.run(measure(d,key,s))
 finally:
    if p.poll()==None:os.killpg(p.pid,signal.SIGTERM);p.wait(timeout=15)
