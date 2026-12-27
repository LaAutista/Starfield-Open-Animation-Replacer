"""Offline Linux x86-64 build of the native Starfield DLL. Requires local SDK inputs."""
import argparse
import concurrent.futures as futures
import hashlib
from pathlib import Path
import re
import shlex
import subprocess as sp

HERE = Path(__file__).resolve().parent
parser = argparse.ArgumentParser(description=__doc__)
for key in ("sdk", "commonlib", "spdlog", "sfse-header", "out"):
    parser.add_argument("--"+key, type=Path, required=True)
options = parser.parse_args()
SDK, LIB, SPD, HEADER = [p.resolve(strict=True) for p in
                         (options.sdk, options.commonlib, options.spdlog, options.sfse_header)]
SHARED = LIB / "lib/commonlib-shared"
OUT = options.out.resolve()
OUT.mkdir(parents=True, exist_ok=False)
SFSE = OUT / "headers"
SFSE.mkdir()
# The SDK declarations remain external. Preserve the original SDK header bytes.
(SFSE / "PluginAPI.h.txt").write_bytes(HEADER.read_bytes())
PINS = {LIB: "9d090c4c521f4f2c1aa00bb05923c380d47ae596",
        SHARED: "9fbb74d628134ab4ea3a3cf5c0ed3f7eeabbd01d",
        SPD: "486b55554f11c9cccc913e11a87085b2a91f706f"}
FLAGS = shlex.split("""--target=x86_64-pc-windows-msvc /nologo /c /std:c++latest /X /EHsc /permissive-
    /MD /O1 /Gy /Gw /DNDEBUG /DWIN32 /D_WIN32_WINNT=0x0a00 /DNOMINMAX /DWIN32_LEAN_AND_MEAN
    /DUNICODE /D_UNICODE /DSPDLOG_COMPILED_LIB /DSPDLOG_WCHAR_TO_UTF8_SUPPORT /DSPDLOG_USE_STD_FORMAT
    /clang:-fms-compatibility-version=19.44 /clang:-Wno-nonportable-include-path /clang:-Wno-invalid-offsetof
    /Brepro""")
FLAGS += ["/imsvc"+str(p) for p in (SDK/"crt/include", *(SDK/"sdk/include"/k for k in ("ucrt","shared","um","winrt")),
                                     LIB/"include", SHARED/"include", SPD/"include", SFSE)]
LINK = ["lld-link","-machine:x64","-opt:ref","-opt:icf","-brepro",
        *("-libpath:"+str(p) for p in (SDK/"crt/lib/x86_64", SDK/"sdk/lib/ucrt/x86_64", SDK/"sdk/lib/um/x86_64"))]
WINLIBS = [x+".lib" for x in "kernel32 advapi32 bcrypt d3d11 d3dcompiler dbghelp dxgi ole32 shell32 user32 version ws2_32 winmm".split()]

def sha(path):
    return hashlib.sha256(path.read_bytes()).hexdigest()

def require(ok, text):
    if not ok:
        raise ValueError(text)

def run(*args):
    return sp.check_output(args, text=True).strip()

def check_tools():
    for path, pin in PINS.items():
        require(run("git", "--no-optional-locks", "-C", path, "rev-parse", "HEAD") == pin and
                not run("git", "--no-optional-locks", "-C", path, "status", "--porcelain"), "Library pin changed")
    require(sha(SFSE/"PluginAPI.h.txt")=="10b834f1490b12fcab965d9c7a49f87bac3a102ed0f25a71611d499bd506c442",
            "SFSE header changed")
    require((SDK/"crt/include/vector").is_file(), "Missing local SDK")
    return {x:run(x,"--version").splitlines()[0] for x in ["clang-cl","rustc","llc","lld-link"]}

def compile_one(job, name, src, pch=None, strict=False):
    out = job/(name+".obj")
    args = ["clang-cl", *FLAGS, "/Fo"+str(out)]
    if pch:
        args += ["/FI"+str(pch)]
    if strict:
        args += ["/W4","/WX"]
    with (job/(name+".log")).open("w") as log:
        r=sp.run([*args, str(src)], cwd=job, stdout=log, stderr=sp.STDOUT)
    require(r.returncode==0, "Compile failed, see "+str(job/(name+".log")))
    return out

def dependencies(job):
    units=[]
    for label,path,pch in (("common",LIB,LIB/"include/SFSE/Impl/PCH.h"),
                           ("shared",SHARED,SHARED/"src/REX/PCH.h"),("spd",SPD,None)):
        for src in sorted((path/"src").rglob("*.cpp")):
            if src.name=="bundled_fmtlib_format.cpp": continue
            name=label+"_"+"_".join(src.relative_to(path/"src").with_suffix("").parts)
            units.append((name,src,pch))
    with futures.ThreadPoolExecutor(max_workers=4) as pool:
        return list(pool.map(lambda x:compile_one(job,*x),units))

def compile_rule(job):
    src=HERE/"engine/src/lib.rs"
    ir=job/"engine.ll"
    obj=job/"engine.obj"
    sp.run(["rustfmt","--edition","2024","--check",src],check=True)
    sp.run(["rustc","--edition","2024","-Dwarnings","--crate-type=lib","--emit=llvm-ir",
            "-C","opt-level=3","-C","panic=abort","-C","overflow-checks=off","-C","codegen-units=1",
            "-o",ir,src],check=True)
    code=ir.read_text()
    api=sorted(re.findall(r'^define win64cc .*?@(sfoar_\w+)\(',code,re.M))
    require(api==["sfoar_choose","sfoar_compile","sfoar_validate"] and " invoke " not in code and
            " asm " not in code and "thread_local" not in code, "Unexpected runtime or API")
    sp.run(["llc","-mtriple=x86_64-pc-windows-msvc","-filetype=obj",ir,"-o",obj],check=True)
    imports=sorted(x.split()[-1] for x in run("llvm-nm","--undefined-only",obj).splitlines())
    require(set(imports)<={"memcpy","memset","memcmp","memmove"} and all(" T "+n in run("llvm-nm",obj) for n in api)
            and "COFF-x86-64" in run("llvm-readobj","--file-headers",obj),"Unexpected Win64 dependencies")
    return dict(object=sha(obj),ir=sha(ir),api=api,imports=imports)


def build():
    print(check_tools(), flush=True)
    rule = compile_rule(OUT)
    print("Rust object", rule["object"], flush=True)
    sp.run(["g++", "-std=c++23", "-Wall", "-Wextra", "-Werror", "-pedantic",
            "-I", SFSE, "-I", HERE/"native", HERE/"tests/session.cpp", "-o", OUT/"session"], check=True)
    sp.run([OUT/"session"], check=True)
    units=dependencies(OUT)
    library=OUT/"sdk.lib"
    sp.run(["llvm-lib", "/OUT:"+str(library), *units], check=True)
    objects=[compile_one(OUT, name, HERE/"native"/(name+".cpp"), strict=True)
             for name in ("plugin", "rules", "database", "binding")]
    dll=OUT/"SFOAR.dll"
    sp.run([*LINK, "-dll", "-out:"+str(dll), OUT/"engine.obj", *objects, library, *WINLIBS],
           check=True, cwd=OUT)
    info=run("llvm-readobj", "--coff-exports", dll)
    require("COFF-x86-64" in info and "Name: SFSEPlugin_Version" in info
            and "Name: SFSEPlugin_Load" in info, "Incorrect target or exports")
    print("DLL", dll, sha(dll), flush=True)

if __name__=="__main__":
    build()
