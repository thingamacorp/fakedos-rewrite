"""Exercise the original DOS dispatcher against its immediate-string candidates.

Stops at command-handler entry. Inlined output and flags are observed directly;
all external runtime calls stay intercepted by Trace.
"""
import json
from pathlib import Path
import re
from capstone import Cs,CS_ARCH_X86,CS_MODE_64
from unicorn.x86_const import UC_X86_REG_RAX,UC_X86_REG_RDI,UC_X86_REG_RSI,UC_X86_REG_RDX,UC_X86_REG_RCX,UC_X86_REG_RIP
from recover_text import Trace,ROOT


class Dispatch(Trace):
    def __init__(self,command):
        super().__init__()
        self.command=command
        self.handler=None
        self.comparisons=[]
        self.methods={int(f["address"],16):f["symbol"] for f in json.loads((ROOT/"research/local/analysis/index.json").read_text())["functions"]}
        a,b=self.encode(command)
        self.uc.reg_write(UC_X86_REG_RDI,a);self.uc.reg_write(UC_X86_REG_RSI,b)
        self.uc.reg_write(UC_X86_REG_RDX,0x200005000) # empty parameters array
    def hook(self,uc,address,size,user):
        name=self.methods.get(address,"")
        if "DOSLogicC" in name and address!=0x1000b5190:
            self.handler=name;uc.emu_stop();return
        instruction=next(self.md.disasm(bytes(uc.mem_read(address,size)),address))
        if instruction.mnemonic=="call":
            target=self.calls.get(address,"")
            if "stringCompareWithSmolCheck" in target:
                left=self.decode(self.reg(UC_X86_REG_RDI),self.reg(UC_X86_REG_RSI));right=self.decode(self.reg(UC_X86_REG_RDX),self.reg(UC_X86_REG_RCX))
                self.comparisons.extend([left,right])
                uc.reg_write(UC_X86_REG_RAX,int(left==right));uc.reg_write(UC_X86_REG_RIP,address+size);return
            if "DOSLogicC" in target:
                self.handler=target;uc.emu_stop();return
            if "_clearScreen" in target:
                self.event("clear");uc.reg_write(UC_X86_REG_RIP,address+size);return
        # A tail call to a Cocoa unlock ends the inlined CLS implementation.
        if instruction.mnemonic=="jmp" and "0x100140934" in instruction.op_str:
            uc.emu_stop();return
        super().hook(uc,address,size,user)


def main():
    path=ROOT/"research/local/analysis/0x1000b5190.asm"
    candidates={"UNKNOWN_COMMAND","REN","RENAME","MKDIR","MD","LM","WIN95","DEFRAG","DELTREE"}
    for literal in re.findall(r"\$(-?0x[0-9a-f]+)",path.read_text()):
        n=int(literal,16)&0xffffffffffffffff
        raw=n.to_bytes(8,"little").rstrip(b"\0")
        try:s=raw.decode("ascii")
        except UnicodeDecodeError:continue
        if re.fullmatch(r"[A-Z][A-Z0-9_:.]{0,14}",s):candidates.add(s)
    result=[]
    probe=Dispatch("UNKNOWN_COMMAND")
    stop=0x200fff000
    from unicorn.x86_const import UC_X86_REG_RSP
    probe.store(probe.reg(UC_X86_REG_RSP),stop)
    probe.uc.emu_start(0x1000b5190,stop,count=100000)
    candidates.update(s for s in probe.comparisons if re.fullmatch(r"[A-Z][A-Z0-9_:.]{0,20}",s))
    candidates.update(["WIN","CHDIR","SNAKE","INVADERS","AUTO","C:","BOOT.EXE"])
    for cmd in sorted(candidates):
        trace=Dispatch(cmd)
        # run() expects a RET; handler-entry stop is deliberate here.
        stop=0x200fff000;trace.store(trace.reg(UC_X86_REG_RSP),stop)
        trace.uc.emu_start(0x1000b5190,stop,count=100000)
        result.append({"command":cmd,"handler":trace.handler,"events":trace.events})
    (ROOT/"research/local/recovered/dispatch.json").write_text(json.dumps(result,indent=2))
    for item in result:print(item["command"],item["handler"] or item["events"])


if __name__=="__main__":main()
