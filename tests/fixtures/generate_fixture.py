# Generates tests/fixtures/rekordbox_sample.xml, a synthetic rekordbox export.
# Run: python3 tests/fixtures/generate_fixture.py > tests/fixtures/rekordbox_sample.xml
# Comments after each track list the special case it covers.
import sys
from xml.sax.saxutils import quoteattr
from urllib.parse import quote

# (id, artist, title, genre, bpm, tonality, bitrate, kind, total, playcount, rating, marks, extra)
# marks: list of (name, type, start, end, num, rgb)
I=("Intro",0,0.1,None,0,(40,226,20)); B=("Break",0,96.0,None,1,(48,90,255)); D=("Drop",0,128.0,None,2,(230,40,40)); O=("Outro",0,320.0,None,3,(224,100,27))
FULL=[I,B,D,O]
MEM=[("",0,0.1,None,-1,None)]
COLOR_ONLY=[("",0,0.2,None,0,(40,226,20)),("",0,64.0,None,1,(48,90,255)),("",0,96.0,None,2,(230,40,40))]
LOOP=[("Loop 8",4,32.0,35.5,-1,None),("Hot Loop",4,64.0,65.7,4,(255,140,0))]
T=[
 (1,"Alarmstufe","Stahlwerk","Techno",132.0,"Am",320,"MP3 File",372,14,204,FULL+MEM,{}),
 (2,"Alarmstufe","Stahlwerk (Original Mix)","Techno",132.0,"8A",320,"MP3 File",373,2,102,MEM,{}),   # duplicate of 1
 (3,"Alarmstufe","Stahlwerk (Extended Mix)","Techno",132.0,"Am",320,"MP3 File",455,0,0,MEM,{}),     # not a duplicate (different length)
 (4,"Nachtfalter","Kaltfront","Techno",134.0,"Em",320,"MP3 File",401,7,153,FULL,{}),
 (5,"Nachtfalter","Bunker 3000","Techno",135.0,"9A",256,"MP3 File",389,3,153,COLOR_ONLY,{}),
 (6,"Kreisel & Strom","Pulsar","Techno",136.0,"Bm",320,"MP3 File",410,9,204,FULL,{}),
 (7,"Strom, Kreisel","Pulsar","Techno",136.0,"10A",320,"MP3 File",411,1,0,[],{}),               # duplicate of 6 (artists swapped), no cues
 (8,"Hallraum","Dämmerung","Techno",137.0,"F#m",128,"MP3 File",360,4,102,MEM,{}),               # low bit rate
 (9,"Hallraum","Morgengrau","Techno",138.0,"",320,"MP3 File",395,0,0,MEM,{}),                    # key empty
 (10,"Zentrifuge","Rotor","Techno",138.0,None,320,"MP3 File",402,5,153,FULL,{}),                 # key attribute missing
 (11,"Zentrifuge","Stator","Techno",0.0,"C#m",320,"MP3 File",380,0,0,MEM,{}),                    # BPM 0
 (12,"Zentrifuge","Achse","Techno",None,"G#m",320,"MP3 File",377,0,0,MEM,{}),                    # BPM attribute missing
 (13,None,"Unbekannte Promo","Techno",140.0,"1A",320,"MP3 File",350,2,0,MEM,{}),                 # artist missing
 (14,"Betonmisch","Fundament",None,140.0,"D#m",320,"MP3 File",366,6,153,FULL,{}),                # genre missing
 (15,"Betonmisch","Rohbau","Techno",141.0,"2A",192,"MP3 File",381,1,51,[],{}),                   # low bit rate, no cues
 (16,"Funkenflug","Glut","Hard Techno",142.0,"Bbm",1411,"WAV File",420,11,255,FULL+LOOP,{}),
 (17,"Funkenflug","Asche","Hard Techno",143.0,"3A",128,"WAV File",415,0,0,MEM,{}),               # WAV with small bit rate -> not an MP3, not flagged
 (18,"Sirene","Signal","Hard Techno",144.0,"Fm",320,"MP3 File",398,8,204,FULL,{}),
 (19,"Sirene","Signal","Hard Techno",144.0,"4A",320,"MP3 File",260,0,0,MEM,{}),                  # same names as 18, different length -> not a duplicate
 (20,"Sirene","Notruf","Hard Techno",145.0,"Cm",320,"FLAC File",405,3,153,COLOR_ONLY,{}),
 (21,"Hüpfburg","Trampolin","Bounce",145.0,"5A",320,"MP3 File",240,12,204,FULL,{}),
 (22,"Hüpfburg","Gummiband","Bounce",146.0,"Gm",320,"MP3 File",236,6,153,FULL,{}),
 (23,"Sprungfeder","Boing","Bounce",147.0,"6A",160,"MP3 File",228,9,153,MEM,{}),                 # low bit rate
 (24,"Sprungfeder","Hochsprung","Bounce",148.0,"Dm",320,"MP3 File",231,15,255,FULL,{}),
 (25,"Sprungfeder","Hochsprung","Bounce",148.0,"7A",320,"MP3 File",232,0,0,[],{}),               # duplicate of 24, no cues
 (26,"Pogo Pogo","Stampede","Bounce",149.0,"Am",320,"MP3 File",219,4,102,FULL,{}),
 (27,"Pogo Pogo","Ekstase","Bounce",150.0,"C",320,"MP3 File",225,7,153,FULL,{}),                 # major key
 (28,"Pogo Pogo","Euphorie","Bounce",150.0,"8B",320,"MP3 File",229,2,0,MEM,{}),
 (29,"Flummi","Abprall","Bounce",152.0,"G",320,"AIFF File",241,1,0,COLOR_ONLY,{}),
 (30,"Flummi","Rebound","Bounce",155.0,"??",320,"MP3 File",238,0,0,MEM,{}),                       # unknown key value
 (31,"Gross & Klein","Treppe","Techno",130.0,"Db",320,"MP3 File",420,3,153,FULL,{}),
 (32,"Gross & Klein","Aufzug","Techno",131.0,"Ab",320,"MP3 File",415,0,0,MEM,{}),
 (33,"Klangkörper","Öl & Wasser","Techno",133.0,"Ebm",320,"MP3 File",390,2,102,FULL,{"Comments":"Comment with umlaut ü & symbols <>"}),
 (34,"Kurzschluss","Funke","Hard Techno",139.5,"11B",320,"MP3 File",None,0,0,MEM,{}),          # length missing
 (35,"Kurzschluss","Funke","Hard Techno",139.5,"11B",320,"MP3 File",300,0,0,MEM,{}),           # duplicate of 34 (34 has no length)
 (36,"Taktgeber","Metronom","Techno",128.0,"12B",320,"M4A File",360,1,0,[("Start",0,0.1,None,-1,None),("Peak",0,180.0,None,-1,None),("mix out",0,330.0,None,-1,None)],{}),  # memory cues named Start/Peak/mix out
 (37,"Leerlauf","Ohne Pfad","Techno",134.0,"9B",320,"MP3 File",333,0,0,MEM,{"_noloc":"1"}),     # no Location attribute -> file missing
]

def track_xml(t):
    (tid,artist,title,genre,bpm,ton,br,kind,total,pc,rating,marks,extra)=t
    ext={"MP3 File":"mp3","WAV File":"wav","FLAC File":"flac","AIFF File":"aiff","M4A File":"m4a"}[kind]
    folder="Bounce" if genre=="Bounce" else "Techno"
    fname=f"{artist or 'Unbekannt'} - {title}.{ext}"
    loc="file://localhost/C:/Users/dj/Music/"+quote(folder)+"/"+quote(fname)
    a={"TrackID":str(tid),"Name":title}
    if artist is not None: a["Artist"]=artist
    a["Composer"]=""; a["Album"]=""; a["Grouping"]=""
    if genre is not None: a["Genre"]=genre
    a["Kind"]=kind; a["Size"]=str(10000000+tid)
    if total is not None: a["TotalTime"]=str(total)
    a["DiscNumber"]="0"; a["TrackNumber"]="0"; a["Year"]="2024"
    if bpm is not None: a["AverageBpm"]=f"{bpm:.2f}"
    a["DateModified"]="2024-05-01"; a["DateAdded"]="2024-05-%02d"%(1+tid%28)
    a["BitRate"]=str(br); a["SampleRate"]="44100"; a["Comments"]=""; a["PlayCount"]=str(pc); a["Rating"]=str(rating)
    a["Location"]=loc; a["Remixer"]=""
    if ton is not None: a["Tonality"]=ton
    a["Label"]=""; a["Mix"]=""
    a.update(extra)
    if a.pop("_noloc", None): del a["Location"]
    if tid==16: a["FutureAttribute"]="ignored"
    attrs=" ".join(f'{k}={quoteattr(v)}' for k,v in a.items())
    lines=[f'    <TRACK {attrs}>']
    if bpm:
        lines.append(f'      <TEMPO Inizio="0.025" Bpm="{bpm:.2f}" Metro="4/4" Battito="1"/>')
    for (n,ty,st,en,num,rgb) in marks:
        s=f'      <POSITION_MARK Name={quoteattr(n)} Type="{ty}" Start="{st:.3f}"'
        if en is not None: s+=f' End="{en:.3f}"'
        s+=f' Num="{num}"'
        if rgb: s+=f' Red="{rgb[0]}" Green="{rgb[1]}" Blue="{rgb[2]}"'
        lines.append(s+'/>')
    if tid==16: lines.append('      <UNKNOWN_ELEMENT Foo="bar"/>')
    lines.append('    </TRACK>')
    return "\n".join(lines)

def pl(name, ids, keytype="0"):
    s=f'      <NODE Name={quoteattr(name)} Type="1" KeyType="{keytype}" Entries="{len(ids)}"'
    if not ids: return s+'/>'
    return s+'>\n'+"\n".join(f'        <TRACK Key={quoteattr(str(i))}/>' for i in ids)+'\n      </NODE>'

out=['<?xml version="1.0" encoding="UTF-8"?>','<DJ_PLAYLISTS Version="1.0.0">',
 '  <PRODUCT Name="rekordbox" Version="6.8.5" Company="AlphaTheta"/>',
 f'  <COLLECTION Entries="{len(T)}">']
out+= [track_xml(t) for t in T]
out.append('  </COLLECTION>')
loc5=[l for l in [track_xml(t) for t in T if t[0]==5][0].split() if l.startswith("Location=")][0][10:-1]
out+=['  <PLAYLISTS>','    <NODE Type="0" Name="ROOT" Count="5">',
 '      <NODE Type="0" Name="Gigs" Count="1">',
 '        <NODE Type="0" Name="2024" Count="1">',
 pl("Club Night",[31,1,4,6,8,16,18,20,21,24,27]).replace("\n      ","\n        ").replace('      <NODE','          <NODE',1),
 '        </NODE>','      </NODE>',
 pl("Techno Warmup",[36,31,32,1,33,4,5,6,8]),
 pl("Bounce Peak",[21,22,23,24,26,27,28,29,30]),
 pl("Techno to Bounce",[18,20,4,21,26,1,27,16]),
 pl("Empty",[]),
 pl("With Errors",[1,9999,4,"abc"]),
 pl("Path Playlist",[loc5],keytype="1"),
 '    </NODE>','  </PLAYLISTS>','</DJ_PLAYLISTS>','']
sys.stdout.write("\n".join(out))
