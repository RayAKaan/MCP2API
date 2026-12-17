"""Measure actual advertised MCP tool definitions for an approved catalogue."""
from pathlib import Path
import asyncio,json,sys,tempfile,subprocess
root=Path(__file__).resolve().parents[1]
binary=root/'target/release/mcp2api'
if len(sys.argv)>1:
    from mcp.server.fastmcp import FastMCP
    from mcp.types import ToolAnnotations
    app=FastMCP("catalog")
    def lookup(record_id:int)->str:
        return str(record_id)
    for i in range(250):
        app.add_tool(lookup,annotations=ToolAnnotations(readOnlyHint=True),name=f'lookup_{i:03}',description=f'Read an item by record ID from dataset {i:03}')
    app.run()
else:
    import tiktoken
    from mcp import ClientSession,StdioServerParameters
    from mcp.client.stdio import stdio_client
    tok=tiktoken.get_encoding('cl100k_base')
    def count(x):return len(tok.encode(json.dumps(x,separators=(',',':'),sort_keys=True)))
    async def get(cmd,args):
        async with stdio_client(StdioServerParameters(command=str(cmd),args=args)) as (r,w),ClientSession(r,w) as client:
            await client.initialize()
            schema=[t.model_dump(by_alias=True,exclude_none=True,mode='json') for t in (await client.list_tools()).tools]
            if len(schema)==4:
                r=await client.call_tool('call',{'id':'lab.lookup_249','args':{'record_id':42}})
                assert not r.isError and json.loads(r.content[0].text)['result']['content'][0]['text']=='42'
            return {'tools':len(schema),'tokens':count(schema)}
    with tempfile.TemporaryDirectory() as d:
        cfg=Path(d)/'temp.json'
        def cli(*args):return subprocess.check_output([binary,'--config',cfg,*args])
        cli('init')
        cli('connect','lab','--trusted-local','--',sys.executable,__file__,'server')
        operations=json.loads(cli('list'))['operations']
        assert len(operations)==250
        c=json.loads(cfg.read_text())
        c['grants']={t['id']:t['revision'] for t in operations}
        cfg.write_text(json.dumps(c))
        result=dict(direct=asyncio.run(get(sys.executable,[__file__,'server'])),gateway=asyncio.run(get(binary,['--config',str(cfg),'mcp'])))
        assert result['direct']['tools']==250 and result['gateway']['tools']==4
        print(result)
        (root/'evidence/catalog.json').write_text(json.dumps(result,indent=2))
