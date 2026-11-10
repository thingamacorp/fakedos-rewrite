"""Recover all 30 DOS ghost commands from the actual switch dispatch.

Only execute up to the first typeslow call in each case; no runtime calls allowed.
"""
import json
from pathlib import Path
import struct
from unicorn import Uc, UC_ARCH_X86, UC_MODE_64, UC_HOOK_CODE
from unicorn.x86_const import UC_X86_REG_RDI, UC_X86_REG_RSI, UC_X86_REG_RDX, UC_X86_REG_RSP, UC_X86_REG_R13, UC_X86_REG_RAX, UC_X86_REG_RIP
from capstone import Cs,CS_ARCH_X86,CS_MODE_64
from analyze_original import MachO
from check_original import check

ROOT=Path(__file__).resolve().parents[1]


def recover():
    check(ROOT/"research/local/fakedos-original/FakeDOS/FakeDOS.app/Contents/MacOS/FakeDOS")
    m=MachO(ROOT/"research/local/fakedos-original/FakeDOS/FakeDOS.app/Contents/MacOS/FakeDOS")
    md=Cs(CS_ARCH_X86,CS_MODE_64)
    commands=[]
    for case in range(1,31):
        uc=Uc(UC_ARCH_X86,UC_MODE_64)
        for _,vm,_,off,size in m.segments:
            if size:
                uc.mem_map(vm&~4095,((vm%4096+size+4095)//4096)*4096)
                uc.mem_write(vm,m.raw[off:off+size])
        uc.mem_map(0x200000000,0x100000)
        uc.reg_write(UC_X86_REG_RSP,0x2000ffff0)
        uc.reg_write(UC_X86_REG_R13,0x200000000)
        uc.reg_write(UC_X86_REG_RDI,case)
        result=[]
        variants=[]
        def decode(a,b):
            if b>>60==0xe:return (a.to_bytes(8,"little")+b.to_bytes(8,"little"))[:(b>>56)&15].decode()
            if b>>60==8 and a>>60==0xd:return bytes(uc.mem_read((b&0x7fffffffffffffff)+32,a&0xfffffffffffffff)).decode()
            raise ValueError("Unknown Swift string representation")
        def hook(_uc,address,size,_):
            inst=next(md.disasm(bytes(uc.mem_read(address,size)),address))
            if inst.mnemonic not in ("call","syscall"):return
            if inst.mnemonic=="call" and inst.op_str=="0x1000039f0":
                uc.reg_write(UC_X86_REG_RAX,1);uc.reg_write(UC_X86_REG_RIP,address+size);return
            if inst.mnemonic=="call" and inst.op_str=="0x100140a3c":
                uc.reg_write(UC_X86_REG_RAX,uc.reg_read(UC_X86_REG_RSI));uc.reg_write(UC_X86_REG_RIP,address+size);return
            if inst.mnemonic=="call" and inst.op_str=="0x100055640":
                ptr=uc.reg_read(UC_X86_REG_RDI)
                count=struct.unpack("<Q",uc.mem_read(ptr+16,8))[0]
                for i in range(count):variants.append(decode(*struct.unpack("<QQ",uc.mem_read(ptr+32+i*16,16))))
                a,b=struct.unpack("<QQ",uc.mem_read(ptr+32,16));uc.reg_write(UC_X86_REG_RAX,a);uc.reg_write(UC_X86_REG_RDX,b);uc.reg_write(UC_X86_REG_RIP,address+size);return
            if inst.mnemonic=="syscall" or inst.op_str!="0x10000f0a0":
                raise RuntimeError(f"Case {case}: unexpected instruction at {address:x} before typeslow: {inst.mnemonic} {inst.op_str}")
            a,b=uc.reg_read(UC_X86_REG_RDI),uc.reg_read(UC_X86_REG_RSI)
            text=decode(a,b)
            result.append({"case":case,"text":text,"variants":variants,"errors":bool(uc.reg_read(UC_X86_REG_RDX)&1),"callsite":hex(address)})
            uc.emu_stop()
        uc.hook_add(UC_HOOK_CODE,hook)
        uc.emu_start(0x100010be0,0x100011cea,count=10000)
        if len(result)!=1:
            if case in (23,28):result=[{"case":case,"text":"","variants":[],"errors":False,"callsite":None,"noop":True}]
            else:raise ValueError(f"No command found for case {case}")
        commands.extend(result)
    destination=ROOT/"research/local/recovered/ghost.json"
    destination.write_text(json.dumps({"sha256":m.sha256,"commands":commands},indent=2))
    print(json.dumps(commands,indent=2))


if __name__=="__main__":recover()
