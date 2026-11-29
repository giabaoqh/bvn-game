import argparse, collections, hashlib, io, json, pathlib, struct, zipfile, zlib, xml.etree.ElementTree as ET

def tags(s):
    if s[:3] not in (b'FWS', b'CWS'): raise ValueError('Unsupported SWF')
    b=zlib.decompress(s[8:]) if s[:3]==b'CWS' else s[8:]
    p=(5+4*(b[0]>>3)+7)//8+4
    while p+2<=len(b):
        h=struct.unpack_from('<H',b,p)[0]; p+=2; t=h>>6; n=h&63
        if n==63: n=struct.unpack_from('<I',b,p)[0]; p+=4
        if p+n>len(b): raise ValueError('Truncated SWF tag')
        yield t,b[p:p+n]; p+=n
        if t==0: break

def main():
    p=argparse.ArgumentParser(); p.add_argument('zip',type=pathlib.Path); p.add_argument('--out',type=pathlib.Path,default=pathlib.Path('imported')); a=p.parse_args()
    out=a.out.resolve(); out.mkdir(parents=True,exist_ok=True)
    def write(name,data):
        f=(out/name).resolve(); f.relative_to(out); f.parent.mkdir(parents=True,exist_ok=True); f.write_bytes(data)
    with zipfile.ZipFile(a.zip) as z: swf=z.read('main.swf')
    counts=collections.Counter(); modules=[]
    for t,d in tags(swf):
        if t!=87: continue
        id=struct.unpack_from('<H',d)[0]; x=d[6:]
        if x[:4]==b'PK\x03\x04':
            with zipfile.ZipFile(io.BytesIO(x)) as z:
                for f in z.infolist():
                    if not f.is_dir(): write(f.filename,z.read(f)); counts[pathlib.Path(f.filename).suffix.lower()]+=1
        elif x[:3] in (b'FWS',b'CWS',b'ZWS'):
            name=f'modules/{id}.swf'; write(name,x); modules.append(name)
    root=ET.parse(out/'assets/config/fighter.xml').getroot(); fighters=[]
    for f in root.findall('fighter'):
        info=f.find('file'); face=f.find('face')
        if info is None: continue
        url=info.get('url',''); fighters.append(dict(id=f.get('id'),name=f.get('name'),module=url,start_frame=int(info.get('startFrame','1')),face=dict(face.attrib) if face is not None else {},module_exists=(out/'assets'/url).is_file()))
    report=dict(source_sha256=hashlib.sha256(swf).hexdigest(),counts=dict(counts),modules=modules,fighters=fighters)
    write('manifest.json',json.dumps(report,ensure_ascii=False,indent=2).encode()); print(f'Imported {sum(counts.values())} files, {len(modules)} modules, {len(fighters)} fighter entries')
if __name__=='__main__': main()
