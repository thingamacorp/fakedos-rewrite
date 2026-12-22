"""Recover original font-art tables before Swift dictionary hashing runs."""
import json
import struct
from recover_text import Trace,ROOT
from unicorn.x86_const import UC_X86_REG_RAX,UC_X86_REG_RSI,UC_X86_REG_RIP,UC_X86_REG_RBP


class Art(Trace):
    def __init__(self):
        super().__init__();self.arrays=[];self.stopped=False
    def hook(self,uc,address,size,user):
        instruction=next(self.md.disasm(bytes(uc.mem_read(address,size)),address))
        if instruction.mnemonic=="call":
            name=self.calls.get(address,"")
            if "_swift_allocObject" in name:
                count=self.reg(UC_X86_REG_RSI);p=self.heap;self.heap+=(count+4095)&~4095
                self.arrays.append((p,count));uc.reg_write(UC_X86_REG_RAX,p);uc.reg_write(UC_X86_REG_RIP,address+size);return
            if "_swift_initStaticObject" in name:
                p=self.reg(UC_X86_REG_RSI);count=struct.unpack("<Q",uc.mem_read(p+16,8))[0]
                self.arrays.append((p,32+count*24));uc.reg_write(UC_X86_REG_RAX,p);uc.reg_write(UC_X86_REG_RIP,address+size);return
            if "_DictionaryStorageC8allocate" in name:
                self.stopped=True;uc.emu_stop();return
        super().hook(uc,address,size,user)
    def recover(self,address,sprites=False):
        stop=0x200fff000
        from unicorn.x86_const import UC_X86_REG_RSP
        self.store(self.reg(UC_X86_REG_RSP),stop)
        self.uc.emu_start(address,stop,count=100000)
        tables={}
        # GEM's compiler placed its tuple literal on the stack instead of an
        # Array allocation. Search aligned starts using the same validated layout.
        rbp=self.reg(UC_X86_REG_RBP)
        self.arrays.extend((rbp-offset-32,offset+32) for offset in range(24,2048,8))
        for ptr,size in self.arrays:
            if size>100000:continue
            table={}
            for p in range(ptr+32,ptr+size-23,24):
                try:
                    key=self.decode(*self.words(p))
                    if not (1<=len(key)<=64 if sprites else len(key)==1):break
                    rows_ptr=struct.unpack("<Q",self.uc.mem_read(p+16,8))[0]
                    count=struct.unpack("<Q",self.uc.mem_read(rows_ptr+16,8))[0]
                    if not 4<=count<=(128 if sprites else 32):break
                    rows=[self.decode(*self.words(rows_ptr+32+i*16))for i in range(count)]
                    if not all(1<=len(row)<=(128 if sprites else 32) for row in rows):break
                    table[key]=rows
                except Exception:break
            if len(table)>(0 if sprites else 20):tables.update(table)
        return tables


def invaders_font():
    """invFont 0x10006aba0: [Character: [UInt8]] tuple literal, one byte per 8-pixel row."""
    t=Art();t.recover(0x10006aba0)
    table={}
    for ptr,size in t.arrays:
        for p in range(ptr+32,ptr+size-23,24):
            try:
                a,b=t.words(p)
                # Non-ASCII small strings (the umlauts) carry discriminator 0xA.
                key=(struct.pack("<QQ",a,b)[:(b>>56)&15].decode() if b>>60==0xa else t.decode(a,b))
                rows=struct.unpack("<Q",t.uc.mem_read(p+16,8))[0]
                count=struct.unpack("<Q",t.uc.mem_read(rows+16,8))[0]
                if len(key)!=1 or not 1<=count<=8:break
                table[key]=["".join("#" if byte&(0x80>>x) else "." for x in range(8))for byte in t.uc.mem_read(rows+32,count)]
            except Exception:break
    if len(table)<30 or "A" not in table:raise ValueError(f"Unexpected invFont table ({len(table)} glyphs)")
    return table


def main():
    result={}
    for name,address in [("c64",0x100013050),("gem",0x10004bc40),("windows",0x100138180)]:
        t=Art();result[name]=t.recover(address)
        print(name,len(result[name]),"glyphs; A:",result[name].get("A"))
    index=json.loads((ROOT/"research/local/analysis/index.json").read_text())
    ql=next(f for f in index["functions"] if "qlFontSays" in f["symbol"])
    raw=bytes.fromhex(ql["strings"][0]["text"])
    if len(raw)!=960:raise ValueError("Unexpected QL ROM font length")
    result["ql"]={chr(code):["".join("#" if row&(1<<(7-x))else"." for x in range(6))for row in raw[(code-32)*10:(code-31)*10]]for code in range(32,128)}
    result["invaders"]=invaders_font()
    (ROOT/"research/local/recovered/fonts.json").write_text(json.dumps(result,indent=2))
    sprites=Art().recover(0x100139220,sprites=True)
    p=Art();p.uc.emu_start(0x10013dc30,0x10013dcaf,count=10000)
    pointer=p.reg(UC_X86_REG_RAX)
    raw=bytes(p.uc.mem_read(pointer+32,48))
    palette=[list(raw[i:i+3])for i in range(0,48,3)]
    palette.extend([r,g,b]for r in range(0,256,51)for g in range(0,256,51)for b in range(0,256,51))
    palette.extend([v,v,v]for v in range(8,239,10))
    if len(palette)!=256:raise ValueError("Incorrect Windows UI palette length")
    (ROOT/"research/local/recovered/sprites.json").write_text(json.dumps({"windows":sprites,"palette":palette},indent=2))
    print("Windows sprites:",list(sprites))


if __name__=="__main__":main()
