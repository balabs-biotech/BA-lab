import test from "node:test";
import assert from "node:assert/strict";
import { createGetBatchDetail } from "./get-batch-detail.js";

test("requires organization and batch identifiers",async()=>{
 const useCase=createGetBatchDetail({getById:async()=>({batch:{id:"b"}})});
 await assert.rejects(useCase.execute({batchId:"b"}),/organisation/i);
 await assert.rejects(useCase.execute({organizationId:"o"}),/lot/i);
});

test("forwards scope and discards stale result",async()=>{
 let received;
 const useCase=createGetBatchDetail({getById:async input=>(received=input,{batch:{id:"b"}})});
 const result=await useCase.execute({organizationId:"o",batchId:"b"});
 assert.equal(received.organizationId,"o");
 assert.equal(received.batchId,"b");
 assert.equal(result.batch.id,"b");
 assert.equal(await useCase.execute({organizationId:"o",batchId:"b",isCurrent:()=>false}),null);
});
