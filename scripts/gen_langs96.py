#!/usr/bin/env python3
"""从官方 langs.model.xml 生成 langs_96.tsv（96 语言元数据词表基线）。"""
import sys, xml.etree.ElementTree as ET
root=ET.parse(sys.argv[1]).getroot()
rows=[]
for el in root.iter('Language'):
    name=el.get('name')
    if not name: continue
    kws=[]; seen=set()
    for k in el.findall('Keywords'):
        for w in (k.text or '').split():
            if w not in seen:
                seen.add(w); kws.append(w)
    c=(name, el.get('ext','').strip(), el.get('commentLine',''), el.get('commentStart',''), el.get('commentEnd',''), ' '.join(kws))
    if any('\t' in x or '\n' in x or '\r' in x for x in c): raise SystemExit('control char in '+c[0])
    rows.append('\t'.join(c))
if len(rows)!=96: raise SystemExit(f'expected 96 languages, got {len(rows)}')
open(sys.argv[2],'w',encoding='utf-8').write('\n'.join(rows)+'\n')
print('wrote',len(rows),'languages')
