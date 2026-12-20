"""Recover Linux command comparisons and leaf responses from the original."""
import json
import struct
from recover_text import Trace,ROOT
from pathlib import Path
from unicorn.x86_const import UC_X86_REG_RAX,UC_X86_REG_RDX,UC_X86_REG_RDI,UC_X86_REG_RSI,UC_X86_REG_RCX,UC_X86_REG_R8,UC_X86_REG_R9,UC_X86_REG_RIP,UC_X86_REG_RSP,UC_X86_REG_R13


class UnixTrace(Trace):
    def __init__(self,command,args="",follow=False,address=0x100088db0):
        super().__init__();self.command=command;self.args=args;self.follow=follow;self.address=address;self.comparisons=[];self.unresolved=None
        a,b=self.encode(command);c,d=self.encode(args)
        for r,v in [(UC_X86_REG_RDI,a),(UC_X86_REG_RSI,b),(UC_X86_REG_RDX,c),(UC_X86_REG_RCX,d),(UC_X86_REG_R8,0x200006000),(UC_X86_REG_R9,0x200007000)]:self.uc.reg_write(r,v)
        self.uc.mem_write(0x200006000,struct.pack("<QQ",*self.encode("/root")))
        # DOSLogic's keyboard state and its empty pending-key array.
        self.store(0x200000018,0x20000c000)
        self.store(0x20000c010,0x20000d000)
        self.store(0x20000c020,0x20000e000)
        self.store(self.reg(UC_X86_REG_RSP)+8,0x200008000)
        import re
        import os
        self.output = Path(os.environ.get("FAKEDOS_UNIX_OUT") or ROOT/"research/local/recovered")
        assembly=(ROOT/"research/local/fakedos-disassembly.txt").read_text()
        for line in assembly.splitlines():
            if "literal pool symbol address: __swiftEmptyArrayStorage" in line:
                match=re.match(r"([0-9a-f]+):.*movq\s+(0x[0-9a-f]+)\(%rip\)",line)
                if match:self.store(int(match[1],16)+7+int(match[2],16),0x20000b000)
    def hook(self,uc,address,size,user):
        instruction=next(self.md.disasm(bytes(uc.mem_read(address,size)),address))
        if instruction.mnemonic=="call":
            name=self.calls.get(address,"")
            if address == 0x10005860b:
                # CharacterSet value-witness destroy; our value has no resources.
                uc.reg_write(UC_X86_REG_RIP,address+size);return
            if "SGsE4next10upperBound" in name:
                uc.reg_write(UC_X86_REG_RAX,0);uc.reg_write(UC_X86_REG_RIP,address+size);return
            if "SaySSGSayxGSKsWl" in name:
                uc.reg_write(UC_X86_REG_RAX,0x200009000);uc.reg_write(UC_X86_REG_RIP,address+size);return
            if "DOSScreenC5writeyySSF" in name:
                self.event("write",text=self.decode(self.reg(UC_X86_REG_RDI),self.reg(UC_X86_REG_RSI)));uc.reg_write(UC_X86_REG_RIP,address+size);return
            if "_ArrayBufferV20_consumeAndCreateNew" in name:
                old=self.reg(UC_X86_REG_RCX);count=self.words(old+16)[0]
                p=self.heap;self.heap+=4096;self.store(p+16,count);self.store(p+24,64)
                if count:uc.mem_write(p+32,bytes(uc.mem_read(old+32,count*16)))
                uc.reg_write(UC_X86_REG_RAX,p);uc.reg_write(UC_X86_REG_RIP,address+size);return
            if "E6joined9separator" in name:
                p=self.words(self.reg(UC_X86_REG_R13))[0];count=self.words(p+16)[0]
                sep=self.decode(self.reg(UC_X86_REG_RDI),self.reg(UC_X86_REG_RSI))
                self.return_string(sep.join(self.decode(*self.words(p+32+i*16)) for i in range(count)))
                uc.reg_write(UC_X86_REG_RIP,address+size);return
            if "CustomStringConvertibleP11description" in name:
                self.return_string(str(self.words(self.reg(UC_X86_REG_R13))[0]));uc.reg_write(UC_X86_REG_RIP,address+size);return
            if "SS10FoundationE6format" in name:
                fmt=self.decode(self.reg(UC_X86_REG_RDI),self.reg(UC_X86_REG_RSI))
                value=self.words(self.reg(UC_X86_REG_RDX)+32)[0]
                self.return_string(fmt % value);uc.reg_write(UC_X86_REG_RIP,address+size);return
            if "VMa" in name:
                p=0x200009000;self.store(p-8,p+0x100);self.store(p+0x100+0x40,0)
                uc.reg_write(UC_X86_REG_RAX,p);uc.reg_write(UC_X86_REG_RIP,address+size);return
            if "chkstk_darwin" in name:uc.reg_write(UC_X86_REG_RIP,address+size);return
            if "stringCompareWithSmolCheck" in name:
                a=self.decode(self.reg(UC_X86_REG_RDI),self.reg(UC_X86_REG_RSI));b=self.decode(self.reg(UC_X86_REG_RDX),self.reg(UC_X86_REG_RCX));self.comparisons.extend([a,b]);uc.reg_write(UC_X86_REG_RAX,int(a==b));uc.reg_write(UC_X86_REG_RIP,address+size);return
            if "SS10lowercased" in name or "SS10uppercased" in name:
                s=self.decode(self.reg(UC_X86_REG_RDI),self.reg(UC_X86_REG_RSI));self.return_string(s.lower()if"lowercased"in name else s.upper());uc.reg_write(UC_X86_REG_RIP,address+size);return
            if "E5split9maxSplits" in name:
                text=self.decode(self.reg(UC_X86_REG_R8),self.reg(UC_X86_REG_R9))
                limit=self.reg(UC_X86_REG_RDI)
                tokens=text.split(None,min(limit,1000))
                p=self.heap;self.heap+=(32+32*len(tokens)+4095)&~4095;self.store(p+16,len(tokens));self.store(p+24,2*len(tokens))
                for i,token in enumerate(tokens):uc.mem_write(p+32+i*32,struct.pack("<QQQQ",15,(len(token)<<16)|15,*self.encode(token)))
                uc.reg_write(UC_X86_REG_RAX,p);uc.reg_write(UC_X86_REG_RIP,address+size);return
            if "SS14_fromSubstring" in name:
                self.return_string(self.decode(self.reg(UC_X86_REG_RDX),self.reg(UC_X86_REG_RCX)));uc.reg_write(UC_X86_REG_RIP,address+size);return
            if "SS5countSivg" in name:
                value=self.decode(self.reg(UC_X86_REG_RDI),self.reg(UC_X86_REG_RSI));uc.reg_write(UC_X86_REG_RAX,len(value));uc.reg_write(UC_X86_REG_RIP,address+size);return
            if "DOSLogicC5cp437" in name:
                self.return_string(bytes([self.reg(UC_X86_REG_RDI)&255]).decode("cp437"));uc.reg_write(UC_X86_REG_RIP,address+size);return
            if "DOSLogicC10timeString" in name:
                self.return_string("12:34:56");uc.reg_write(UC_X86_REG_RIP,address+size);return
            if "DOSScreenC12_clearScreen" in name:
                self.event("clear");uc.reg_write(UC_X86_REG_RIP,address+size);return
            if "ContiguousArrayV16_createNewBuffer" in name or "_ArrayBufferV20_consumeAndCreateNew" in name:
                p=self.heap;capacity=max(self.reg(UC_X86_REG_RSI),32);self.heap+=(32+capacity*32+4095)&~4095;self.store(p+16,0);self.store(p+24,capacity*2);self.store(self.reg(UC_X86_REG_R13),p);uc.reg_write(UC_X86_REG_RIP,address+size);return
            if "_swift_isUniquelyReferenced" in name:
                uc.reg_write(UC_X86_REG_RAX,1);uc.reg_write(UC_X86_REG_RIP,address+size);return
            if "_memcpy" in name:
                uc.mem_write(self.reg(UC_X86_REG_RDI),bytes(uc.mem_read(self.reg(UC_X86_REG_RSI),self.reg(UC_X86_REG_RDX))));uc.reg_write(UC_X86_REG_RAX,self.reg(UC_X86_REG_RDI));uc.reg_write(UC_X86_REG_RIP,address+size);return
            if "_$sSS_S10StWOc" in name:
                uc.mem_write(self.reg(UC_X86_REG_RSI),bytes(uc.mem_read(self.reg(UC_X86_REG_RDI),176)));uc.reg_write(UC_X86_REG_RAX,self.reg(UC_X86_REG_RSI));uc.reg_write(UC_X86_REG_RIP,address+size);return
            if "trimmingCharacters" in name:
                self.return_string(self.decode(*self.words(self.reg(UC_X86_REG_R13))).strip());uc.reg_write(UC_X86_REG_RIP,address+size);return
            if "CharacterSetV11whitespaces" in name:
                uc.reg_write(UC_X86_REG_RIP,address+size);return
            if "FoundationE8contains" in name:
                source=self.decode(*self.words(self.reg(UC_X86_REG_R13)))
                try:needle=self.decode(self.reg(UC_X86_REG_RDI),self.reg(UC_X86_REG_RSI))
                except ValueError:needle=self.decode(*self.words(self.reg(UC_X86_REG_RDI)))
                uc.reg_write(UC_X86_REG_RAX,int(needle in source));uc.reg_write(UC_X86_REG_RIP,address+size);return
            if "SS9hasPrefix" in name or "SS9hasSuffix" in name:
                source=self.decode(self.reg(UC_X86_REG_RDX),self.reg(UC_X86_REG_RCX));needle=self.decode(self.reg(UC_X86_REG_RDI),self.reg(UC_X86_REG_RSI));uc.reg_write(UC_X86_REG_RAX,int(source.startswith(needle)if"hasPrefix"in name else source.endswith(needle)));uc.reg_write(UC_X86_REG_RIP,address+size);return
            if "_swift_initStaticObject" in name:
                uc.reg_write(UC_X86_REG_RAX,self.reg(UC_X86_REG_RSI));uc.reg_write(UC_X86_REG_RIP,address+size);return
            if "_swift_allocObject" in name:
                p=self.heap;self.heap+=(self.reg(UC_X86_REG_RSI)+4095)&~4095;uc.reg_write(UC_X86_REG_RAX,p);uc.reg_write(UC_X86_REG_RIP,address+size);return
            if "DOSLogicC" in name:
                if "mydelayyySiF" in name:return super().hook(uc,address,size,user)
                if self.follow and ("debian" in name or "unixMan" in name):return
                self.unresolved=name;uc.emu_stop();return
        try:super().hook(uc,address,size,user)
        except RuntimeError as e:self.unresolved=str(e);uc.emu_stop()
    def trace(self):
        self.store(self.reg(UC_X86_REG_RSP),0x200fff000)
        try:self.uc.emu_start(self.address,0x200fff000,count=100000)
        except Exception as error:self.unresolved=f"Trace stopped at {self.reg(UC_X86_REG_RIP):x}: {error}"
        if self.reg(UC_X86_REG_RIP)!=0x200fff000 and self.unresolved is None:self.unresolved="Instruction budget exhausted"
        return {"command":self.command,"args":self.args,"events":self.events,"unresolved":self.unresolved}


def main():
    probe=UnixTrace("unknown_command");result=probe.trace()
    commands=sorted(set(probe.comparisons)-{"unknown_command"})
    rows=[]
    for command in commands:
        if " " not in command and command:rows.append(UnixTrace(command,follow=True).trace())
    for command,args in [("df","-h"),("free","-h"),("uname","-a"),("ip","addr"),("ip","route"),("systemctl","status"),("systemctl","list-units"),("ps","aux"),("ss","-tuln"),("apt","update"),("apt","upgrade")]:
        rows.append(UnixTrace(command,args,follow=True).trace())
    output={"commands":commands,"probe":result,"responses":rows}
    probe.output.mkdir(parents=True,exist_ok=True)
    (probe.output/"unix-dispatch.json").write_text(json.dumps(output,indent=2))
    print("Commands:",commands)
    for r in rows:print(r["command"],len(r["events"]),r["unresolved"] or "complete leaf trace")


if __name__=="__main__":main()
