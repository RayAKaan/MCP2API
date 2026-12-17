export interface View {
 pointer?:string; expect?:number; unique?:string; range?:[string,number,number];
 filter?:[string,unknown]; distinct?:string; sort?:string; descending?:boolean;
 fields?:string[]; limit?:number; aggregate?:"count"|`sum:${string}`;
}
export type Call={id:string;bindings?:Record<string,[number,string]>;args?:Record<string,unknown>;revision?:string;view?:View}
export type Plan={calls:Call[];group?:{key:string;sum:string;filter?:[string,unknown];limit:number;materialize?:boolean};serial?:boolean;pages?:{offset:string;size:number;total:number};join?:[string,string];combine?:View}
export type Result<T>={result:T;receipt:string|{id:string;state:"complete";approval:string;strategy:string;time:number;operations:string[];elapsed_us:number;source_bytes:number;result_bytes:number;ok:true}}
export class MCP2API {
 private key:string
 private url:string
 constructor(token:string,port=8787){
  if(!Number.isInteger(port)||port<1||port>65535)throw new Error("Invalid port")
  this.key=token
  this.url="http://127.0.0.1:"+port+"/v1/"
 }
 async request<T>(method:string,data?:unknown):Promise<T>{
  const response=await fetch(this.url+method,{method:data===undefined?"GET":"POST",redirect:"error",
   headers:{"Content-Type":"application/json",Authorization:"Bearer "+this.key},
   body:data===undefined?undefined:JSON.stringify(data),signal:AbortSignal.timeout(35000)})
  if(!response.ok)throw new Error("MCP2API "+response.status+" "+await response.text())
  return await response.json() as T
 }
 start(p:Plan){return this.request<{execution:string}>("run",{...p,mode:"start"})}
 status(execution:string){return this.request<{state:string;completed:number[];complete:boolean}>("run",{execution,mode:"status"})}
 slice(execution:string,cursor=0,size=32){return this.request("run",{mode:"slice",execution,cursor,size})}
 part(execution:string,index:number){return this.request("run",{execution,index,mode:"part"})}
 result<T=unknown>(execution:string){return this.request<Result<T>>("run",{execution,mode:"result"})}
 cancel(execution:string){return this.request("run",{execution,mode:"cancel"})}
 resume(execution:string,confirm_repeat:boolean){return this.request("run",{execution,confirm_repeat,mode:"resume"})}
 preview(p:Plan){return this.request("preview",p)}
 receipt(id:string){if(!/^[0-9a-f]{20}$/.test(id))throw new Error("Invalid receipt");return this.request("receipts/"+id)}
 list(){return this.request("tools")}
 search(query:string){return this.request("search",{query})}
 inspect(id:string){return this.request("inspect",{id})}
 call<T=unknown>(c:Call & {compact?:boolean}){return this.request<Result<T>>("call",c)}
 run<T=unknown>(p:Plan & {compact?:boolean}){return this.request<Result<T>>("run",p)}
}

/** Returns a single text block only when no distinct data would be lost. */
export function modelText(envelope:Result<unknown>):string {
 const raw=envelope.result as Record<string,unknown>
 if(Object.keys(raw).some(k=>!["content","structuredContent","isError"].includes(k)) ||
    ("isError" in raw && raw.isError!==false)) throw new Error("Keep full result")
 if(!Array.isArray(raw.content)||raw.content.length!==1)throw new Error("Expected one text block")
 const b=raw.content[0]
 if(b?.type!=="text"||typeof b.text!=="string"||Object.keys(b).length!==2)throw new Error("Keep full result")
 if("structuredContent" in raw){
   const s=raw.structuredContent as Record<string,unknown>
   if(s?.result!==b.text||Object.keys(s).length!==1)throw new Error("Distinct structured content")
 }
 return b.text
}
