"""Exercise a real MCP Streamable HTTP upstream on loopback."""
import tempfile,sys,time,subprocess,json
from pathlib import Path
binary=Path(__file__).resolve().parents[1]/'target/release/mcp2api'
if len(sys.argv)>1:
    from mcp.server.fastmcp import FastMCP
    m=FastMCP('remote',host='127.0.0.1',port=18445)
    from mcp.types import ToolAnnotations
    @m.tool(annotations=ToolAnnotations(readOnlyHint=True))
    def square(x:int)->int:
        return x*x
    m.run(transport='streamable-http')
else:
    with tempfile.TemporaryDirectory() as d:
        def run(*args):return subprocess.check_output([binary,'--config',Path(d)/'c.json',*args])
        p=subprocess.Popen([sys.executable,__file__,'server'])
        try:
            import socket
            for _ in range(300):
                try:
                    with socket.create_connection(("127.0.0.1",18445),timeout=1):break
                except OSError:time.sleep(.1)
            run('init')
            run('connect','remote','--url','http://127.0.0.1:18445/mcp')
            response=json.loads(run('list'))
            assert response['operations'],response
            op=response['operations'][0]
            run('grant',op['id'],op['revision'])
            x=json.loads(run('call','remote.square','{"x":12}'))
            assert x['result']['structuredContent']['result']==144,x
            print('Streamable HTTP server discovery, approval and square(12) = 144 passed')
        finally:
            p.terminate();p.wait()
