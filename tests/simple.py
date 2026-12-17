from platform3 import *
from mcp import ClientSession,StdioServerParameters
from mcp.client.stdio import stdio_client
import asyncio,tiktoken
async def bench():
 tok=tiktoken.get_encoding('cl100k_base')
 with tempfile.TemporaryDirectory() as tmp:
    cfg=profile(Path(tmp),('sales',))
    async with stdio_client(StdioServerParameters(command=str(binary),args=['--config',str(cfg),'mcp'])) as (r,w),ClientSession(r,w) as c:
        await c.initialize()
        a=call();sizes=[]
        for i in range(32):
            res=await c.call_tool('call',a);assert not res.isError
            text=res.content[0].text;out=json.loads(text)
            raw=out['result']['content'][0]['text'];assert json.loads(raw)==[dict(id=42)]
            sizes.append(dict(args=len(tok.encode(json.dumps(a,separators=(',',':')))),result=len(tok.encode(text)),answer=len(tok.encode(raw))))
        (root/'evidence/simple.json').write_text(json.dumps(sizes))
asyncio.run(bench())
