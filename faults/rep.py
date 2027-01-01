import sys
p,a,b=sys.argv[1:4]
a=a.encode().decode('unicode_escape'); b=b.encode().decode('unicode_escape')
s=open(p,encoding='utf-8',newline='').read()
assert a in s,(p,a)
open(p,'w',encoding='utf-8',newline='\n').write(s.replace(a,b,1))
