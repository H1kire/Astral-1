import * as THREE from "three";

interface CachedSurface {
  color: Blob;
  height: Blob;
  bytes: number;
}

interface CachedKtx2Tile {
  x: number;
  y: number;
  width: number;
  height: number;
  column: number;
  row: number;
  color: Blob;
  heightMap: Blob;
}

interface CachedKtx2Surface {
  tiles: CachedKtx2Tile[];
  bytes: number;
}

export interface Ktx2SurfaceTileData {
  x: number;
  y: number;
  width: number;
  height: number;
  column: number;
  row: number;
  color: Uint8Array;
  heightMap: Uint8Array;
}

/** Validate the fixed 2×2 layout expected by the tiled planetary material. */
export function validateKtx2SurfaceTiles(tiles: readonly Ktx2SurfaceTileData[]): void {
  if (tiles.length !== 4) throw new RangeError("A KTX2 surface must contain exactly four tiles.");
  const first = tiles[0];
  if (!first || !Number.isSafeInteger(first.width) || first.width <= 0 || !Number.isSafeInteger(first.height) || first.height <= 0) throw new RangeError("KTX2 surface tile dimensions must be positive safe integers.");
  const seen = new Set<string>();
  for (const tile of tiles) {
    if (!Number.isSafeInteger(tile.column) || !Number.isSafeInteger(tile.row) || (tile.column !== 0 && tile.column !== 1) || (tile.row !== 0 && tile.row !== 1)) throw new RangeError("KTX2 surface tiles must use a 2×2 row/column layout.");
    const key = String(tile.column) + ":" + String(tile.row);
    if (seen.has(key)) throw new RangeError("KTX2 surface contains a duplicate tile coordinate.");
    seen.add(key);
    if (tile.width !== first.width || tile.height !== first.height || tile.x !== tile.column * first.width || tile.y !== tile.row * first.height) throw new RangeError("KTX2 surface tiles must have matching dimensions and contiguous coordinates.");
    if (!(tile.color instanceof Uint8Array) || tile.color.byteLength === 0 || !(tile.heightMap instanceof Uint8Array) || tile.heightMap.byteLength === 0) throw new RangeError("KTX2 color and height payloads must be non-empty byte arrays.");
  }
  if (seen.size !== 4) throw new RangeError("KTX2 surface is missing one or more tile coordinates.");
}
/**
 * Compressed CPU-side cache for procedural planetary surfaces.
 * It retains legacy WebP pairs and independent Basis Universal KTX2 tile pairs
 * under one shared LRU byte budget. GPU textures are recreated only while a
 * body is inside its own SOI.
 */
interface PersistentKtx2Tile {
  x:number;y:number;width:number;height:number;column:number;row:number;
  color:ArrayBuffer;heightMap:ArrayBuffer;
}
interface PersistentKtx2Record {
  id:string;version:1;generatorVersion:string;bytes:number;updatedAt:number;tiles:PersistentKtx2Tile[];
}
interface PersistentRasterizedTile { x:number;y:number;width:number;height:number;column:number;row:number;colorPng:ArrayBuffer;heightPng:ArrayBuffer; }
interface PersistentRasterizedRecord { id:string;version:1;generatorVersion:string;resolution:number;bytes:number;updatedAt:number;tiles:PersistentRasterizedTile[]; }
interface PersistentRasterCheckpointRecord { id:string;version:1;generatorVersion:string;resolution:number;completedRows:number;totalRows:number;bytes:number;updatedAt:number;colorPng:ArrayBuffer;heightPng:ArrayBuffer; }
export const SURFACE_GENERATOR_VERSION = "astral-surface-2027.01.01.7-pixel-center-equirectangular";

export interface RasterizedSurfaceCheckpoint { resolution:number;completedRows:number;totalRows:number;colorPng:Uint8Array;heightPng:Uint8Array; }
export interface RasterizedSurfaceTileData { x:number;y:number;width:number;height:number;column:number;row:number;colorPng:Uint8Array;heightPng:Uint8Array; }

export class CompressedSurfaceCache {
  private readonly entries = new Map<string, CachedSurface>();
  private readonly ktx2Entries = new Map<string, CachedKtx2Surface>();
  private readonly bitmaps = new Map<string, ImageBitmap[]>();
  private readonly decodedSizes = new Map<string, number>();
  private bytes = 0;
  private decodedBytes = 0;
  private clock = 0;
  private readonly lastUsed = new Map<string, number>();
  private persistentDatabase:Promise<IDBDatabase|null>|null=null;
  // Keep the three durable stores bounded independently: at most 768 MiB total
  // across completed KTX2, reusable PNG tiles and resumable raster checkpoints.
  private persistentMaxBytes=256*1024*1024;
  private rasterizedMaxBytes=256*1024*1024;

  constructor(readonly maxBytes = 192 * 1024 * 1024) {
    if (!Number.isSafeInteger(maxBytes) || maxBytes <= 0) {
      throw new RangeError("Surface cache budget must be a positive safe integer.");
    }
  }

  /** Compressed Blob bytes retained in RAM. */
  get sizeBytes(): number { return this.bytes; }
  /** Estimated decoded canvas/bitmap backing-store bytes for high-resolution surfaces. */
  get decodedSizeBytes(): number { return this.decodedBytes; }
  get count(): number { return this.entries.size + this.ktx2Entries.size; }
  has(id: string): boolean { return this.entries.has(id) || this.ktx2Entries.has(id); }
  hasKtx2(id: string): boolean { return this.ktx2Entries.has(id); }

  /** Store independently encoded KTX2 tiles under the same compressed RAM budget. */
  storeKtx2(id: string, tiles: readonly Ktx2SurfaceTileData[]): boolean {
    validateKtx2SurfaceTiles(tiles);
    // Check the complete payload before copying any tile bytes into Blob storage.
    const bytes = tiles.reduce((sum, tile) => sum + tile.color.byteLength + tile.heightMap.byteLength, 0);
    if (!Number.isSafeInteger(bytes) || bytes <= 0 || bytes > this.maxBytes) return false;
    const cachedTiles: CachedKtx2Tile[] = tiles.map(tile => ({
      x: tile.x,
      y: tile.y,
      width: tile.width,
      height: tile.height,
      column: tile.column,
      row: tile.row,
      color: new Blob([tile.color.slice().buffer as ArrayBuffer], { type: "image/ktx2" }),
      heightMap: new Blob([tile.heightMap.slice().buffer as ArrayBuffer], { type: "image/ktx2" })
    }));

    this.removeCompressedEntry(id);
    this.ktx2Entries.set(id, { tiles: cachedTiles, bytes });
    this.bytes += bytes;
    this.touch(id);
    this.trim(id);
    return this.ktx2Entries.has(id);
  }

  /** Return KTX2 tile payloads without decoding them into CPU bitmaps. */
  async restoreKtx2(id: string, signal?: AbortSignal): Promise<Ktx2SurfaceTileData[] | null> {
    const entry = this.ktx2Entries.get(id);
    if (!entry) return null;
    const throwIfAborted = () => {
      if (signal?.aborted) throw new DOMException("Surface cache restore aborted.", "AbortError");
    };
    this.touch(id);
    const restored: Ktx2SurfaceTileData[] = [];
    for (const tile of entry.tiles) {
      throwIfAborted();
      const colorBuffer = await tile.color.arrayBuffer();
      throwIfAborted();
      const heightBuffer = await tile.heightMap.arrayBuffer();
      throwIfAborted();
      restored.push({
        x: tile.x,
        y: tile.y,
        width: tile.width,
        height: tile.height,
        column: tile.column,
        row: tile.row,
        color: new Uint8Array(colorBuffer),
        heightMap: new Uint8Array(heightBuffer)
      });
    }
    throwIfAborted();
    return restored;
  }

  private openPersistentDatabase():Promise<IDBDatabase|null>{
    if(typeof indexedDB==="undefined")return Promise.resolve(null);
    if(this.persistentDatabase)return this.persistentDatabase;
    this.persistentDatabase=new Promise(resolve=>{
      const request=indexedDB.open("astral-planetary-surfaces",4);
      request.onupgradeneeded=()=>{
        const database=request.result;
        if(!database.objectStoreNames.contains("surfaces"))database.createObjectStore("surfaces",{keyPath:"id"});
        if(!database.objectStoreNames.contains("rasterized"))database.createObjectStore("rasterized",{keyPath:"id"});
        if(!database.objectStoreNames.contains("checkpoints"))database.createObjectStore("checkpoints",{keyPath:"id"});
        if(!database.objectStoreNames.contains("metadata"))database.createObjectStore("metadata",{keyPath:"key"});
      };
      request.onsuccess=()=>{
        const database=request.result;
        try{
          const transaction=database.transaction(["surfaces","rasterized","checkpoints","metadata"],"readwrite");
          const metadata=transaction.objectStore("metadata");
          const versionRequest=metadata.get("generator-version");
          versionRequest.onsuccess=()=>{
            const stored=versionRequest.result as {key:string;value:string}|undefined;
            if(stored?.value!==SURFACE_GENERATOR_VERSION){
              transaction.objectStore("surfaces").clear();
              transaction.objectStore("rasterized").clear();
              transaction.objectStore("checkpoints").clear();
              metadata.put({key:"generator-version",value:SURFACE_GENERATOR_VERSION});
              console.info(`[Astral] Surface cache generator version changed: ${stored?.value??"legacy/unknown"} → ${SURFACE_GENERATOR_VERSION}; all stale IndexedDB surface data cleared.`);
            }
          };
          transaction.oncomplete=()=>resolve(database);
          transaction.onerror=()=>{database.close();resolve(null);};
          transaction.onabort=()=>{database.close();resolve(null);};
        }catch{
          database.close();
          resolve(null);
        }
      };
      request.onerror=()=>resolve(null);
      request.onblocked=()=>resolve(null);
    });
    return this.persistentDatabase;
  }

  /** Persist completed KTX2 bytes across reloads; GPU textures are never persisted. */
  async persistKtx2(id:string,tiles:readonly Ktx2SurfaceTileData[]):Promise<boolean>{
    validateKtx2SurfaceTiles(tiles);
    const bytes=tiles.reduce((sum,tile)=>sum+tile.color.byteLength+tile.heightMap.byteLength,0);
    if(!Number.isSafeInteger(bytes)||bytes<=0||bytes>this.persistentMaxBytes)return false;
    const database=await this.openPersistentDatabase();
    if(!database)return false;
    const record:PersistentKtx2Record={
      id,version:1,generatorVersion:SURFACE_GENERATOR_VERSION,bytes,updatedAt:Date.now(),
      tiles:tiles.map(tile=>({
        x:tile.x,y:tile.y,width:tile.width,height:tile.height,column:tile.column,row:tile.row,
        color:tile.color.slice().buffer as ArrayBuffer,
        heightMap:tile.heightMap.slice().buffer as ArrayBuffer
      }))
    };
    return new Promise((resolve,reject)=>{
      const transaction=database.transaction(["surfaces","rasterized"],"readwrite");
      const store=transaction.objectStore("surfaces");
      transaction.objectStore("rasterized").delete(id);
      const all=store.getAll();
      all.onsuccess=()=>{
        const records=all.result as PersistentKtx2Record[];
        let total=records.reduce((sum,item)=>sum+(item.id===id?0:item.bytes||0),0)+bytes;
        if(total>this.persistentMaxBytes){
          const victims=records.filter(item=>item.id!==id).sort((a,b)=>(a.updatedAt||0)-(b.updatedAt||0));
          for(const victim of victims){
            if(total<=this.persistentMaxBytes)break;
            store.delete(victim.id);
            total-=victim.bytes||0;
          }
        }
        if(total<=this.persistentMaxBytes)store.put(record);
        else transaction.abort();
      };
      transaction.oncomplete=()=>resolve(true);
      transaction.onerror=()=>reject(transaction.error??new Error("IndexedDB surface transaction failed."));
      transaction.onabort=()=>resolve(false);
    });
  }

  /** Whether the browser exposes a writable persistent surface database. */
  async isPersistentStorageAvailable():Promise<boolean>{
    return (await this.openPersistentDatabase())!==null;
  }

  /**
   * Ask the browser to retain this origin's data and size the local surface
   * budget from the quota actually available on this device.
   */
  async preparePersistentStorage():Promise<{available:boolean;persisted:boolean;quotaBytes:number;usageBytes:number;budgetBytes:number}>{
    const database=await this.openPersistentDatabase();
    if(!database)return {available:false,persisted:false,quotaBytes:0,usageBytes:0,budgetBytes:0};
    let persisted=false,quotaBytes=0,usageBytes=0;
    try{
      const storage=navigator.storage;
      if(storage?.persist)persisted=await storage.persist();
      if(storage?.estimate){
        const estimate=await storage.estimate();
        quotaBytes=Number.isFinite(estimate.quota)?Number(estimate.quota):0;
        usageBytes=Number.isFinite(estimate.usage)?Number(estimate.usage):0;
      }
    }catch{/* storage estimates and persistence grants are best-effort */}
    const availableBytes=quotaBytes>0?Math.max(0,quotaBytes-usageBytes-128*1024*1024):256*1024*1024;
    const budgetBytes=Math.min(2*1024*1024*1024,Math.floor(availableBytes*0.8));
    this.persistentMaxBytes=Math.floor(budgetBytes*0.45);
    this.rasterizedMaxBytes=Math.floor(budgetBytes*0.45);
    return {available:true,persisted,quotaBytes,usageBytes,budgetBytes};
  }

  /** Check both durable surface stores in one IndexedDB transaction. */
  async hasPersistentSurface(id:string):Promise<boolean>{
    const database=await this.openPersistentDatabase();
    if(!database)return false;
    return new Promise((resolve,reject)=>{
      const transaction=database.transaction(["surfaces","rasterized"],"readonly");
      const ktxRequest=transaction.objectStore("surfaces").get(id);
      const rasterRequest=transaction.objectStore("rasterized").get(id);
      let ktxRecord:PersistentKtx2Record|undefined;
      let rasterRecord:PersistentRasterizedRecord|undefined;
      ktxRequest.onsuccess=()=>{ktxRecord=ktxRequest.result as PersistentKtx2Record|undefined;};
      rasterRequest.onsuccess=()=>{rasterRecord=rasterRequest.result as PersistentRasterizedRecord|undefined;};
      transaction.oncomplete=()=>{
        const a=ktxRecord?.tiles?.[0];
        const validKtx=!!ktxRecord&&ktxRecord.version===1&&ktxRecord.generatorVersion===SURFACE_GENERATOR_VERSION&&Array.isArray(ktxRecord.tiles)&&ktxRecord.tiles.length===4&&Number.isSafeInteger(ktxRecord.bytes)&&ktxRecord.bytes>0&&!!a&&a.width>0&&a.height>0&&
          ktxRecord.tiles.every(tile=>(tile.column===0||tile.column===1)&&(tile.row===0||tile.row===1)&&tile.width===a.width&&tile.height===a.height&&tile.x===tile.column*a.width&&tile.y===tile.row*a.height&&tile.color instanceof ArrayBuffer&&tile.color.byteLength>0&&tile.heightMap instanceof ArrayBuffer&&tile.heightMap.byteLength>0)&&
          new Set(ktxRecord.tiles.map(tile=>tile.column+":"+tile.row)).size===4;
        const b=rasterRecord?.tiles?.[0];
        const validRaster=!!rasterRecord&&rasterRecord.version===1&&rasterRecord.generatorVersion===SURFACE_GENERATOR_VERSION&&Number.isSafeInteger(rasterRecord.resolution)&&rasterRecord.resolution>=2&&rasterRecord.resolution%2===0&&Array.isArray(rasterRecord.tiles)&&rasterRecord.tiles.length===4&&Number.isSafeInteger(rasterRecord.bytes)&&rasterRecord.bytes>0&&!!b&&b.width>0&&b.height>0&&b.width*2===rasterRecord.resolution&&b.height*2===rasterRecord.resolution/2&&
          rasterRecord.tiles.every(tile=>(tile.column===0||tile.column===1)&&(tile.row===0||tile.row===1)&&tile.width===b.width&&tile.height===b.height&&tile.x===tile.column*b.width&&tile.y===tile.row*b.height&&tile.colorPng instanceof ArrayBuffer&&tile.colorPng.byteLength>0&&tile.heightPng instanceof ArrayBuffer&&tile.heightPng.byteLength>0)&&
          new Set(rasterRecord.tiles.map(tile=>tile.column+":"+tile.row)).size===4;
        resolve(validKtx||validRaster);
      };
      transaction.onerror=()=>reject(transaction.error??new Error("IndexedDB combined surface lookup failed."));
      transaction.onabort=()=>reject(transaction.error??new Error("IndexedDB combined surface lookup aborted."));
    });
  }

  /** Check for a completed durable KTX2 result without loading its tile payloads. */
  async hasPersistentKtx2(id:string):Promise<boolean>{
    const database=await this.openPersistentDatabase();
    if(!database)return false;
    const record=await new Promise<PersistentKtx2Record|null>((resolve,reject)=>{
      const request=database.transaction("surfaces","readonly").objectStore("surfaces").get(id);
      request.onsuccess=()=>resolve((request.result as PersistentKtx2Record|undefined)??null);
      request.onerror=()=>reject(request.error??new Error("IndexedDB KTX2 cache lookup failed."));
    });
    const first=record?.tiles?.[0];
    const valid=!!record&&record.version===1&&record.generatorVersion===SURFACE_GENERATOR_VERSION&&Array.isArray(record.tiles)&&record.tiles.length===4&&Number.isSafeInteger(record.bytes)&&record.bytes>0&&!!first&&first.width>0&&first.height>0&&
      record.tiles.every(tile=>(tile.column===0||tile.column===1)&&(tile.row===0||tile.row===1)&&tile.width===first.width&&tile.height===first.height&&tile.x===tile.column*first.width&&tile.y===tile.row*first.height&&tile.color instanceof ArrayBuffer&&tile.color.byteLength>0&&tile.heightMap instanceof ArrayBuffer&&tile.heightMap.byteLength>0)&&
      new Set(record.tiles.map(tile=>tile.column+":"+tile.row)).size===4;
    if(record&&!valid)void this.deletePersistentRecord("surfaces",id);
    return valid;
  }

  /** Check whether reusable PNG raster tiles already exist on disk. */
  async hasPersistentRasterized(id:string):Promise<boolean>{
    const database=await this.openPersistentDatabase();
    if(!database)return false;
    const record=await new Promise<PersistentRasterizedRecord|null>((resolve,reject)=>{
      const request=database.transaction("rasterized","readonly").objectStore("rasterized").get(id);
      request.onsuccess=()=>resolve((request.result as PersistentRasterizedRecord|undefined)??null);
      request.onerror=()=>reject(request.error??new Error("IndexedDB raster cache lookup failed."));
    });
    const first=record?.tiles?.[0];
    const valid=!!record&&record.version===1&&record.generatorVersion===SURFACE_GENERATOR_VERSION&&Number.isSafeInteger(record.resolution)&&record.resolution>=2&&record.resolution%2===0&&Array.isArray(record.tiles)&&record.tiles.length===4&&Number.isSafeInteger(record.bytes)&&record.bytes>0&&!!first&&first.width>0&&first.height>0&&first.width*2===record.resolution&&first.height*2===record.resolution/2&&
      record.tiles.every(tile=>(tile.column===0||tile.column===1)&&(tile.row===0||tile.row===1)&&tile.width===first.width&&tile.height===first.height&&tile.x===tile.column*first.width&&tile.y===tile.row*first.height&&tile.colorPng instanceof ArrayBuffer&&tile.colorPng.byteLength>0&&tile.heightPng instanceof ArrayBuffer&&tile.heightPng.byteLength>0)&&
      new Set(record.tiles.map(tile=>tile.column+":"+tile.row)).size===4;
    if(record&&!valid)void this.deletePersistentRecord("rasterized",id);
    return valid;
  }

  private async deletePersistentRecord(storeName:"surfaces"|"rasterized"|"checkpoints",id:string):Promise<void>{
    const database=await this.openPersistentDatabase();if(!database)return;
    await new Promise<void>(resolve=>{
      try{
        const transaction=database.transaction(storeName,"readwrite");
        transaction.objectStore(storeName).delete(id);
        transaction.oncomplete=()=>resolve();
        transaction.onerror=()=>resolve();
        transaction.onabort=()=>resolve();
      }catch{resolve();}
    });
  }

  /** Persist rasterized PNG tiles without running Basis encoding or allocating GPU resources. */
  async persistRasterized(id:string,resolution:number,tiles:readonly RasterizedSurfaceTileData[]):Promise<boolean>{
    if(tiles.length!==4||!Number.isSafeInteger(resolution)||resolution<2)throw new RangeError("Raster cache requires four tiles and a valid resolution.");
    const first=tiles[0];
    const seen=new Set<string>();
    for(const tile of tiles){
      const key=tile.column+":"+tile.row;
      if(!Number.isSafeInteger(tile.column)||!Number.isSafeInteger(tile.row)||tile.column<0||tile.column>1||tile.row<0||tile.row>1||seen.has(key))throw new RangeError("Raster cache tiles must use a unique 2×2 layout.");
      seen.add(key);
      if(tile.width!==first.width||tile.height!==first.height||tile.x!==tile.column*first.width||tile.y!==tile.row*first.height)throw new RangeError("Raster cache tile coordinates are not contiguous.");
      if(!(tile.colorPng instanceof Uint8Array)||tile.colorPng.byteLength===0||!(tile.heightPng instanceof Uint8Array)||tile.heightPng.byteLength===0)throw new RangeError("Raster cache PNG payloads must be non-empty.");
    }
    const bytes=tiles.reduce((sum,tile)=>sum+tile.colorPng.byteLength+tile.heightPng.byteLength,0);
    if(!Number.isSafeInteger(bytes)||bytes<=0||bytes>this.rasterizedMaxBytes)return false;
    const database=await this.openPersistentDatabase();
    if(!database)return false;
    const record:PersistentRasterizedRecord={
      id,version:1,generatorVersion:SURFACE_GENERATOR_VERSION,resolution,bytes,updatedAt:Date.now(),
      tiles:tiles.map(tile=>({x:tile.x,y:tile.y,width:tile.width,height:tile.height,column:tile.column,row:tile.row,colorPng:tile.colorPng.slice().buffer as ArrayBuffer,heightPng:tile.heightPng.slice().buffer as ArrayBuffer}))
    };
    return new Promise(resolve=>{
      const transaction=database.transaction("rasterized","readwrite");
      const store=transaction.objectStore("rasterized");
      const all=store.getAll();
      all.onsuccess=()=>{
        const records=all.result as PersistentRasterizedRecord[];
        let total=records.reduce((sum,item)=>sum+(item.id===id?0:item.bytes||0),0)+bytes;
        const victims=records.filter(item=>item.id!==id).sort((a,b)=>(a.updatedAt||0)-(b.updatedAt||0));
        for(const victim of victims){if(total<=this.rasterizedMaxBytes)break;store.delete(victim.id);total-=victim.bytes||0;}
        if(total<=this.rasterizedMaxBytes)store.put(record);else transaction.abort();
      };
      transaction.oncomplete=()=>resolve(true);
      transaction.onerror=()=>resolve(false);
      transaction.onabort=()=>resolve(false);
    });
  }

  /** Restore rasterized PNG tiles for later high-priority Basis encoding. */
  async restorePersistentRasterized(id:string,signal?:AbortSignal):Promise<{resolution:number;tiles:RasterizedSurfaceTileData[]}|null>{
    if(signal?.aborted)throw new DOMException("Raster cache restore aborted.","AbortError");
    const database=await this.openPersistentDatabase();
    if(!database)return null;
    const record=await new Promise<PersistentRasterizedRecord|null>((resolve,reject)=>{
      const request=database.transaction("rasterized","readonly").objectStore("rasterized").get(id);
      request.onsuccess=()=>resolve((request.result as PersistentRasterizedRecord|undefined)??null);
      request.onerror=()=>reject(request.error??new Error("IndexedDB raster cache read failed."));
    });
    if(signal?.aborted)throw new DOMException("Raster cache restore aborted.","AbortError");
    if(!record||record.version!==1||record.generatorVersion!==SURFACE_GENERATOR_VERSION||!Array.isArray(record.tiles)||record.tiles.length!==4)return null;
    if(!Number.isSafeInteger(record.resolution)||record.resolution<2||record.resolution%2!==0)return null;
    const tiles=record.tiles.map(tile=>({
      x:tile.x,y:tile.y,width:tile.width,height:tile.height,column:tile.column,row:tile.row,
      colorPng:new Uint8Array(tile.colorPng),heightPng:new Uint8Array(tile.heightPng)
    }));
    const seen=new Set(tiles.map(tile=>tile.column+":"+tile.row));
    const first=tiles[0];
    const validLayout=!!first&&first.width>0&&first.height>0&&first.width*2===record.resolution&&first.height*2===record.resolution/2&&
      tiles.every(tile=>Number.isSafeInteger(tile.column)&&Number.isSafeInteger(tile.row)&&
        (tile.column===0||tile.column===1)&&(tile.row===0||tile.row===1)&&
        tile.width===first.width&&tile.height===first.height&&tile.x===tile.column*first.width&&tile.y===tile.row*first.height&&
        tile.colorPng.byteLength>0&&tile.heightPng.byteLength>0);
    if(seen.size!==4||!validLayout){
      void this.deletePersistentRecord("rasterized",id);
      return null;
    }
    if(signal?.aborted)throw new DOMException("Raster cache restore aborted.","AbortError");
    void this.touchPersistentRasterized(id);
    return {resolution:record.resolution,tiles};
  }

  /** Save a resumable row checkpoint when a planet leaves its owning primary body's Laplace sphere. */
  async persistRasterCheckpoint(id:string,checkpoint:RasterizedSurfaceCheckpoint):Promise<boolean>{
    const {resolution,completedRows,totalRows,colorPng,heightPng}=checkpoint;
    if(!Number.isSafeInteger(resolution)||resolution<2||!Number.isSafeInteger(completedRows)||completedRows<1||!Number.isSafeInteger(totalRows)||completedRows>=totalRows||!(colorPng instanceof Uint8Array)||!(heightPng instanceof Uint8Array)||!colorPng.byteLength||!heightPng.byteLength)throw new RangeError("Raster checkpoint is invalid.");
    const bytes=colorPng.byteLength+heightPng.byteLength;
    if(!Number.isSafeInteger(bytes)||bytes<=0||bytes>this.rasterizedMaxBytes)return false;
    const database=await this.openPersistentDatabase();if(!database)return false;
    const record:PersistentRasterCheckpointRecord={id,version:1,generatorVersion:SURFACE_GENERATOR_VERSION,resolution,completedRows,totalRows,bytes,updatedAt:Date.now(),colorPng:colorPng.slice().buffer as ArrayBuffer,heightPng:heightPng.slice().buffer as ArrayBuffer};
    return new Promise(resolve=>{
      const transaction=database.transaction("checkpoints","readwrite");
      const store=transaction.objectStore("checkpoints");
      const all=store.getAll();
      all.onsuccess=()=>{
        const records=all.result as PersistentRasterCheckpointRecord[];
        let total=records.reduce((sum,item)=>sum+(item.id===id?0:item.bytes||0),0)+bytes;
        const victims=records.filter(item=>item.id!==id).sort((a,b)=>(a.updatedAt||0)-(b.updatedAt||0));
        for(const victim of victims){if(total<=this.rasterizedMaxBytes)break;store.delete(victim.id);total-=victim.bytes||0;}
        if(total<=this.rasterizedMaxBytes)store.put(record);else transaction.abort();
      };
      transaction.oncomplete=()=>resolve(true);
      transaction.onerror=()=>resolve(false);
      transaction.onabort=()=>resolve(false);
    });
  }

  /** Restore the exact completed scanline boundary; remaining rows are deterministic. */
  async restoreRasterCheckpoint(id:string,resolution:number):Promise<RasterizedSurfaceCheckpoint|null>{
    const database=await this.openPersistentDatabase();if(!database)return null;
    const record=await new Promise<PersistentRasterCheckpointRecord|null>((resolve,reject)=>{
      const request=database.transaction("checkpoints","readonly").objectStore("checkpoints").get(id);
      request.onsuccess=()=>resolve((request.result as PersistentRasterCheckpointRecord|undefined)??null);
      request.onerror=()=>reject(request.error??new Error("IndexedDB raster checkpoint read failed."));
    });
    if(!record||record.version!==1||record.generatorVersion!==SURFACE_GENERATOR_VERSION||record.resolution!==resolution||record.completedRows<=0||record.completedRows>=record.totalRows)return null;
    void this.touchRasterCheckpoint(id);
    return {resolution:record.resolution,completedRows:record.completedRows,totalRows:record.totalRows,colorPng:new Uint8Array(record.colorPng),heightPng:new Uint8Array(record.heightPng)};
  }

  async clearRasterCheckpoint(id:string):Promise<void>{
    const database=await this.openPersistentDatabase();if(!database)return;
    await new Promise<void>(resolve=>{
      const transaction=database.transaction("checkpoints","readwrite");
      transaction.objectStore("checkpoints").delete(id);
      transaction.oncomplete=()=>resolve();transaction.onerror=()=>resolve();transaction.onabort=()=>resolve();
    });
  }

  private async touchRasterCheckpoint(id:string):Promise<void>{
    const database=await this.openPersistentDatabase();if(!database)return;
    try{const transaction=database.transaction("checkpoints","readwrite");const store=transaction.objectStore("checkpoints");const request=store.get(id);request.onsuccess=()=>{if(request.result){request.result.updatedAt=Date.now();store.put(request.result);}};}catch{/* checkpoint recency is best-effort */}
  }

  private async touchPersistentKtx2(id:string):Promise<void>{
    const database=await this.openPersistentDatabase();if(!database)return;
    try{
      const transaction=database.transaction("surfaces","readwrite");
      const store=transaction.objectStore("surfaces");
      const request=store.get(id);
      request.onsuccess=()=>{
        const record=request.result as PersistentKtx2Record|undefined;
        if(record&&record.generatorVersion===SURFACE_GENERATOR_VERSION){
          record.updatedAt=Date.now();
          store.put(record);
        }
      };
    }catch{/* cache recency is best-effort */}
  }

  private async touchPersistentRasterized(id:string):Promise<void>{
    const database=await this.openPersistentDatabase();if(!database)return;
    try{const tx=database.transaction("rasterized","readwrite");const store=tx.objectStore("rasterized");const request=store.get(id);request.onsuccess=()=>{if(request.result){request.result.updatedAt=Date.now();store.put(request.result);}};}catch{/* cache recency is best-effort */}
  }

  /** Restore compressed KTX2 bytes from disk-backed browser storage. */
  async restorePersistentKtx2(id:string,signal?:AbortSignal):Promise<Ktx2SurfaceTileData[]|null>{
    const throwIfAborted=()=>{if(signal?.aborted)throw new DOMException("Persistent surface restore aborted.","AbortError");};
    throwIfAborted();
    const database=await this.openPersistentDatabase();
    if(!database)return null;
    const record=await new Promise<PersistentKtx2Record|null>((resolve,reject)=>{
      const transaction=database.transaction("surfaces","readonly");
      const request=transaction.objectStore("surfaces").get(id);
      request.onsuccess=()=>resolve((request.result as PersistentKtx2Record|undefined)??null);
      request.onerror=()=>reject(request.error??new Error("IndexedDB surface read failed."));
    });
    throwIfAborted();
    if(!record||record.version!==1||record.generatorVersion!==SURFACE_GENERATOR_VERSION||!Array.isArray(record.tiles))return null;
    const tiles:Ktx2SurfaceTileData[]=record.tiles.map(tile=>({
      x:tile.x,y:tile.y,width:tile.width,height:tile.height,column:tile.column,row:tile.row,
      color:new Uint8Array(tile.color),heightMap:new Uint8Array(tile.heightMap)
    }));
    validateKtx2SurfaceTiles(tiles);
    throwIfAborted();
    // Refresh only metadata. Rewriting every compressed tile here needlessly
    // duplicates large buffers and performs a full-store quota scan on each visit.
    void this.touchPersistentKtx2(id);
    return tiles;
  }

  private removeCompressedEntry(id: string): void {
    const webp = this.entries.get(id);
    if (webp) {
      this.bytes -= webp.bytes;
      this.entries.delete(id);
    }
    const ktx2 = this.ktx2Entries.get(id);
    if (ktx2) {
      this.bytes -= ktx2.bytes;
      this.ktx2Entries.delete(id);
    }
    if (!this.entries.has(id) && !this.ktx2Entries.has(id)) this.lastUsed.delete(id);
  }

  async store(id: string, color: THREE.Texture, height: THREE.Texture): Promise<boolean> {
    const colorCanvas = color.image as HTMLCanvasElement | undefined;
    const heightCanvas = height.image as HTMLCanvasElement | undefined;
    if (!colorCanvas || !heightCanvas || typeof colorCanvas.toBlob !== "function" ||
        typeof heightCanvas.toBlob !== "function") return false;

    // Count active canvas backing stores even if compression later fails.
    this.trackDecodedSource(id, (colorCanvas.width * colorCanvas.height + heightCanvas.width * heightCanvas.height) * 4);
    // WebP keeps the CPU cache compact. The height map uses maximum quality to
    // minimize quantization artifacts in the terrain bump channel.
    const [colorBlob, heightBlob] = await Promise.all([
      this.encode(colorCanvas, "image/webp", 0.9),
      this.encode(heightCanvas, "image/webp", 1)
    ]);
    const bytes = colorBlob.size + heightBlob.size;
    if (bytes > this.maxBytes) return false;

    this.removeCompressedEntry(id);
    this.entries.set(id, { color: colorBlob, height: heightBlob, bytes });
    this.bytes += bytes;
    this.touch(id);
    this.trim(id);
    return this.entries.has(id);
  }

  async restore(id: string, signal?: AbortSignal): Promise<{ color: THREE.CanvasTexture; height: THREE.CanvasTexture } | null> {
    const entry = this.entries.get(id);
    if (!entry) return null;
    const throwIfAborted = () => {
      if (signal?.aborted) throw new DOMException("Surface cache restore aborted.", "AbortError");
    };
    this.touch(id);
    let colorBitmap: ImageBitmap | null = null;
    let heightBitmap: ImageBitmap | null = null;
    let colorTexture: THREE.CanvasTexture | null = null;
    let heightTexture: THREE.CanvasTexture | null = null;
    try {
      throwIfAborted();
      // Decode sequentially: if navigation cancels the first decode, do not
      // start allocating the second full-resolution bitmap.
      colorBitmap = await createImageBitmap(entry.color);
      throwIfAborted();
      heightBitmap = await createImageBitmap(entry.height);
      throwIfAborted();
      colorTexture = this.makeTexture(colorBitmap, true);
      heightTexture = this.makeTexture(heightBitmap, false);
      throwIfAborted();
      // A repeated restore must not leave an older decoded pair alive.
      this.releaseGpu(id);
      this.bitmaps.set(id, [colorBitmap, heightBitmap]);
      this.trackDecodedSource(id, (colorBitmap.width * colorBitmap.height + heightBitmap.width * heightBitmap.height) * 4);
      return { color: colorTexture, height: heightTexture };
    } catch (error) {
      colorTexture?.dispose();
      heightTexture?.dispose();
      colorBitmap?.close();
      heightBitmap?.close();
      throw error;
    }
  }

  releaseGpu(id: string): void {
    const images = this.bitmaps.get(id);
    if (images) {
      for (const bitmap of images) bitmap.close();
      this.bitmaps.delete(id);
    }
    const decodedSize = this.decodedSizes.get(id) ?? 0;
    this.decodedBytes = Math.max(0, this.decodedBytes - decodedSize);
    this.decodedSizes.delete(id);
  }

  private trackDecodedSource(id: string, bytes: number): void {
    if (!Number.isSafeInteger(bytes) || bytes < 0) {
      throw new RangeError("Decoded surface memory estimate must be a non-negative safe integer.");
    }
    const previous = this.decodedSizes.get(id) ?? 0;
    const nextTotal = this.decodedBytes + bytes - previous;
    if (!Number.isSafeInteger(nextTotal) || nextTotal < 0) {
      throw new RangeError("Decoded surface memory accounting exceeded the safe integer range.");
    }
    this.decodedSizes.set(id, bytes);
    this.decodedBytes = nextTotal;
  }

  private makeTexture(bitmap: ImageBitmap, colorData: boolean): THREE.CanvasTexture {
    const texture = new THREE.CanvasTexture(bitmap);
    texture.colorSpace = colorData ? THREE.LinearSRGBColorSpace : THREE.NoColorSpace;
    texture.wrapS = THREE.RepeatWrapping;
    texture.wrapT = THREE.ClampToEdgeWrapping;
    texture.anisotropy = 8;
    texture.generateMipmaps = true;
    texture.minFilter = THREE.LinearMipmapLinearFilter;
    texture.magFilter = THREE.LinearFilter;
    texture.needsUpdate = true;
    return texture;
  }

  private encode(canvas: HTMLCanvasElement, type: string, quality?: number): Promise<Blob> {
    return new Promise((resolve, reject) => {
      canvas.toBlob(blob => blob ? resolve(blob) : reject(new Error("Surface cache image encoding failed.")), type, quality);
    });
  }

  touch(id: string): void {
    this.lastUsed.set(id, ++this.clock);
  }

  private trim(protectedId: string): void {
    while (this.bytes > this.maxBytes && (this.entries.size + this.ktx2Entries.size) > 0) {
      let oldestId: string | null = null;
      let oldest = Number.POSITIVE_INFINITY;
      for (const id of [...this.entries.keys(), ...this.ktx2Entries.keys()]) {
        if (id === protectedId) continue;
        const used = this.lastUsed.get(id) ?? 0;
        if (used < oldest) { oldest = used; oldestId = id; }
      }
      if (!oldestId) break;
      this.removeCompressedEntry(oldestId);
      this.lastUsed.delete(oldestId);
    }
  }
}
