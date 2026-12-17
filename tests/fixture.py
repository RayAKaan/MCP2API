import sys,json
from mcp.server.fastmcp import FastMCP
from mcp.types import CallToolResult,TextContent,ToolAnnotations
name=sys.argv[1]
app=FastMCP(name)
def url(r,n):return f'https://example.invalid/{r}/issues/{n}'
@app.tool(annotations=ToolAnnotations(readOnlyHint=True))
def records(case:str)->CallToolResult:
    """Read fixture records."""
    if case=='error':raise ValueError('page unavailable')
    if case=='mixed':return CallToolResult(content=[TextContent(type='text',text='summary')],structuredContent={'proof':42})
    if case.startswith('page'):
        offset=int(case[4:])*500
        return CallToolResult(content=[TextContent(type='text',text=json.dumps([dict(id=i,score=i%100) for i in range(offset,offset+500)],separators=(',',':')))])
    if case=='top':rows=[dict(id=i,score=i%100) for i in range(10000)]
    elif case=='small':rows=[dict(id=42)]
    elif name=='issues':rows=[dict(repo=r,n=i,url=url(r,i),open=i!=3) for r in ['a','b'] for i in range(1,101)]
    else:rows=[dict(id=i,ref=ref,utc=ts) for i,(ref,ts) in enumerate([(url('a',42),1000000),(url('a',42),1000000),('#42',1000000),(url('b',2),395200),(url('a',3),999999),(url('b',4),395199),(url('b',5),1000001)])]
    return CallToolResult(content=[TextContent(type='text',text=json.dumps(rows,separators=(',',':')))])
app.run()
