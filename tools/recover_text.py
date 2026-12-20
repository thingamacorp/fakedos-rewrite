"""Bounded static execution of text-producing routines with all calls stubbed.

Recover actual output order, blank lines and C64 demo timing. This isn't a Mac
runtime: no Cocoa/Swift runtime code, OS services, syscalls, or network can run.
"""
import json
from pathlib import Path
import re
import struct
from capstone import Cs,CS_ARCH_X86,CS_MODE_64
from unicorn import Uc,UC_ARCH_X86,UC_MODE_64,UC_HOOK_CODE
from unicorn.x86_const import UC_X86_REG_RAX,UC_X86_REG_RDX,UC_X86_REG_RDI,UC_X86_REG_RSI,UC_X86_REG_R13,UC_X86_REG_R12,UC_X86_REG_RSP,UC_X86_REG_RIP,UC_X86_REG_XMM0
from analyze_original import MachO
from check_original import check

ROOT=Path(__file__).resolve().parents[1]


class Trace:
    def __init__(self):
        binary=ROOT/"research/local/fakedos-original/FakeDOS/FakeDOS.app/Contents/MacOS/FakeDOS"
        check(binary)
        self.m=MachO(binary)
        self.uc=uc=Uc(UC_ARCH_X86,UC_MODE_64)
        for _,vm,_,off,size in self.m.segments:
            if size:
                uc.mem_map(vm&~4095,((vm%4096+size+4095)//4096)*4096)
                uc.mem_write(vm,self.m.raw[off:off+size])
        uc.mem_map(0x200000000,0x1000000)
        uc.reg_write(UC_X86_REG_RSP,0x200ffff00)
        uc.reg_write(UC_X86_REG_R13,0x200000000)
        uc.reg_write(UC_X86_REG_R12,0)
        self.store(0x200000010,0x200001000)
        self.store(0x200001030,5) # logic warp field when used as C64 logic
        self.store(0x200000028,0x200002000)
        self.events=[]
        self.heap=0x200010000
        assembly=(ROOT/"research/local/fakedos-disassembly.txt").read_text()
        self.calls={}
        for line in assembly.splitlines():
            match=re.match(r"([0-9a-f]+):.*\tcallq\t(.+)",line)
            if match:self.calls[int(match[1],16)]=match[2]
        self.md=Cs(CS_ARCH_X86,CS_MODE_64)
        uc.hook_add(UC_HOOK_CODE,self.hook)

    def store(self,p,v):self.uc.mem_write(p,struct.pack("<Q",v))
    def reg(self,r):return self.uc.reg_read(r)
    def words(self,p):return struct.unpack("<QQ",self.uc.mem_read(p,16))
    def decode(self,a,b):
        if b>>60==0xe:return(a.to_bytes(8,"little")+b.to_bytes(8,"little"))[:(b>>56)&15].decode()
        if b>>60==8 and a>>60==0xd:return bytes(self.uc.mem_read((b&0x7fffffffffffffff)+32,a&0xfffffffffffffff)).decode()
        if b>>60==8 and a>>60==1:return bytes(self.uc.mem_read((b&0x7fffffffffffffff)+32,a&0xfffffffffffffff)).decode()
        if (a,b)==(0,0):return ""
        raise ValueError(f"Unknown Swift string {a:x} {b:x}")
    def encode(self,s):
        b=s.encode()
        if len(b)<=15:
            v=b.ljust(15,b"\0")+bytes([0xe0|len(b)])
            return struct.unpack("<QQ",v)
        p=self.heap;self.heap+=(len(b)+64+15)&~15;self.uc.mem_write(p+32,b+b"\0")
        return 0xd000000000000000|len(b),0x8000000000000000|p
    def return_string(self,s):
        a,b=self.encode(s);self.uc.reg_write(UC_X86_REG_RAX,a);self.uc.reg_write(UC_X86_REG_RDX,b)
    def event(self,kind,**values):
        if kind=="delay" and self.events and self.events[-1]["kind"]=="delay":self.events[-1]["ms"]+=values["ms"]
        else:self.events.append({"kind":kind,**values})
    def hook(self,uc,address,size,_):
        instruction=next(self.md.disasm(bytes(uc.mem_read(address,size)),address))
        if instruction.mnemonic=="syscall":raise RuntimeError("Syscalls forbidden")
        if instruction.mnemonic!="call":return
        name=self.calls.get(address,"UNKNOWN")
        if "writelnyySSF" in name:
            self.event("line",text=self.decode(self.reg(UC_X86_REG_RDI),self.reg(UC_X86_REG_RSI)))
        elif "C64Session" in name and "typeyySSKF" in name:
            self.event("type",text=self.decode(self.reg(UC_X86_REG_RDI),self.reg(UC_X86_REG_RSI)))
        elif "C64Session" in name and "newlineyyF" in name:self.event("line",text="")
        elif "mydelayyySiF" in name:self.event("delay",ms=self.reg(UC_X86_REG_RDI))
        elif "C64Session" in name and ("presentyyF" in name or "checkKeysyyKF" in name):pass
        elif "_swift_unownedRetainStrong" in name:uc.reg_write(UC_X86_REG_RAX,self.reg(UC_X86_REG_RDI))
        elif "_objc_opt_self" in name:uc.reg_write(UC_X86_REG_RAX,self.reg(UC_X86_REG_RDI))
        elif "sleepForTimeInterval:" in name:
            seconds=struct.unpack("<d",self.reg(UC_X86_REG_XMM0).to_bytes(16,"little")[:8])[0]
            self.event("delay",ms=round(seconds*1000*9/5))
        elif "Objc message:" in name or "_swift_once" in name or "DebugLogC3log" in name:pass
        elif "padding8toLength" in name:
            s=self.decode(*self.words(self.reg(UC_X86_REG_R13)));self.return_string(s.ljust(self.reg(UC_X86_REG_RDI)))
        elif "SS6append" in name:
            p=self.reg(UC_X86_REG_R13);s=self.decode(*self.words(p))+self.decode(self.reg(UC_X86_REG_RDI),self.reg(UC_X86_REG_RSI));uc.mem_write(p,struct.pack("<QQ",*self.encode(s)))
        elif "_StringGutsV4grow" in name:pass
        elif "instantiateConcreteType" in name or "_$sS2SSysWl" in name:uc.reg_write(UC_X86_REG_RAX,0x200009000)
        elif "_swift_arrayDestroy" in name:pass
        elif any(s in name for s in ("_swift_bridgeObjectRelease","_swift_bridgeObjectRetain","_swift_release","_swift_beginAccess","_swift_endAccess")):pass
        else:raise RuntimeError(f"Unsupported call at {address:x}: {name}")
        uc.reg_write(UC_X86_REG_RIP,address+size)

    def run(self,address):
        stop=0x200fff000
        self.store(self.reg(UC_X86_REG_RSP),stop)
        self.uc.emu_start(address,stop,count=1000000)
        if self.reg(UC_X86_REG_RIP)!=stop:raise RuntimeError("Instruction budget exceeded")
        return self.events


def main():
    output={}
    for name,address in [("mem",0x1000b6bb0),("chkdsk",0x1000b7610),("help",0x1000b6a50),("c64",0x1000527c0)]:
        t=Trace();events=t.run(address);output[name]=events
        print(name,len(events),"events")
    dest=ROOT/"research/local/recovered/text-traces.json"
    dest.write_text(json.dumps(output,indent=2))


if __name__=="__main__":main()
