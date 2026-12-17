"""Python 3 standard-library client for the local Rust service."""
from http.client import HTTPConnection
import json

class MCP2API:
    def __init__(self, token, port=8787):
        self.token, self.port = token, int(port)

    def _request(self, action, data=None):
        client = HTTPConnection("127.0.0.1", self.port, timeout=35)
        try:
            client.request("GET" if data is None else "POST", "/v1/"+action,
                           None if data is None else json.dumps(data),
                           {"Authorization": "Bearer "+self.token, "Content-Type": "application/json"})
            response = client.getresponse()
            body = response.read()
            if response.status != 200:
                raise RuntimeError(response.status, body.decode())
            return json.loads(body)
        finally:
            client.close()

    def list(self): return self._request("tools")
    def search(self, query): return self._request("search", {"query": query})
    def inspect(self, identifier): return self._request("inspect", {"id": identifier})
    def call(self, identifier, args, **options): return self._request("call", dict(id=identifier,args=args,**options))
    def run(self, calls, **options): return self._request("run", dict(calls=calls,**options))
    def preview(self, calls, **options): return self._request("preview", dict(calls=calls,**options))
    def start(self,calls,**options): return self.run(calls,mode="start",**options)
    def status(self,execution): return self._request("run",dict(mode="status",execution=execution))
    def slice(self,execution,cursor=0,size=32): return self._request("run",dict(mode="slice",execution=execution,cursor=cursor,size=size))
    def part(self,execution,index): return self._request("run",dict(mode="part",execution=execution,index=index))
    def result(self,execution): return self._request("run",dict(mode="result",execution=execution))
    def cancel(self,execution): return self._request("run",dict(mode="cancel",execution=execution))
    def resume(self,execution,*,confirm_repeat): return self._request("run",dict(mode="resume",execution=execution,confirm_repeat=confirm_repeat))
    def receipt(self, identifier):
        if len(identifier)!=20 or not all(c in "0123456789abcdef" for c in identifier):
            raise ValueError("Invalid receipt")
        return self._request("receipts/"+identifier)

def model_text(envelope):
    """Extract one unambiguous text block. Keep the original envelope for audit."""
    raw = envelope["result"]
    if set(raw) - {"content", "isError", "structuredContent"} or raw.get("isError", False) is not False:
        raise ValueError("Keep full result")
    blocks = raw.get("content")
    if not isinstance(blocks,list) or len(blocks)!=1:
        raise ValueError("Expected one text block")
    block = blocks[0]
    text = block.get("text")
    if not isinstance(text,str) or block != {"type":"text", "text":text}:
        raise ValueError("Keep full result")
    if "structuredContent" in raw and raw["structuredContent"] != {"result":text}:
        raise ValueError("Distinct structured content")
    return text
