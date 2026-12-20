// One cycle of gentle shortening and relaxation, shared across scales.
fn twitch()->f32 {return .5-.5*cos(2.27*T());}

fn belly(p:vec3f)->vec2f {
    let t=twitch();
    let x=p.x/(1.-.094*t);
    let q=vec3f(x,p.y-.067*cos(2.72*x),p.z);
    let r=length(q.yz);
    let width=.345+.024*t;
    let flesh=sd_ell(q,vec3f(.872,width,width*.92));
    let tendon=sd_cone_cap(vec3f(abs(x),q.yz),vec3f(.56,0.,0.),vec3f(1.083,0.,0.),.171,.058);
    let tissue=smin(flesh,tendon,.128);
    // Fenestration exposes the coursing bundles beneath the investing fascia.
    let window=min(q.z-.032,.565-abs(x+.036));
    let angle=atan2(q.z,q.y+.00001);
    let furrow=.006*cos(24.*angle+2.42*x)*smoothstep(.1,.24,r);
    var h=vec2f(max(tissue+furrow,window),select(1.,2.,tendon<flesh));
    let span=.093+.009*t-.072*min(x*x,1.);
    let row=clamp(round(q.y/span),-3.,3.);
    let bundle=length(vec2f(q.y-row*span,q.z-.037))-.479*span;
    h=U2(h,vec2f(max(bundle,flesh+.019),3.));
    return vec2f(.71*h.x,h.y);
}

fn fascicle(p:vec3f)->vec2f {
    let t=twitch();
    let q=vec3f(p.x/(1.-.06*t),p.y-.041*sin(3.*p.x),p.z);
    let r=length(q.yz);
    let scale=.221+.006*t;
    let outer=.616+.015*t;
    let sheath=max(abs(r-outer)-.037,max(-q.x-.933,q.x+.155-.33*q.y));
    // Stagger the exposed ends so the fibre profiles can be followed.
    let ij=clamp(round(q.yz/scale),vec2f(-2.),vec2f(2.));
    let local=q.yz-ij*scale;
    let tip=.557+.335*hash2(ij+3.)-.23*ij.y*.5;
    let fibre=max(length(local)-.451*scale,max(q.x-tip,-q.x-.924));
    let group=max(fibre,r-outer+.039);
    let sheet=max(r-outer+.026,max(q.x+.08,-q.x-.922));
    var h=U2(vec2f(sheath,1.),vec2f(group,2.));
    h=U2(h,vec2f(sheet,3.));
    let capillary=sd_cap(q,vec3f(-.879,-.5,.394),vec3f(.666,-.34,.353),.029+.002*sin(T()*6.));
    h=U2(h,vec2f(capillary,4.));
    return vec2f(.86*h.x,h.y);
}

fn fibreCell(p:vec3f)->vec2f {
    let q=vec3f(p.x/(1.-.079*twitch()),p.yz/(1.+.037*twitch()));
    let r=length(q.yz);
    let rim=sd_cyl_x(q,1.,.392);
    let cut=min(q.z-.026,q.x+.392);
    let shell=max(rim,cut);
    var h=vec2f(shell,select(1.,2.,r<.361&&q.x> -.399));
    let k=clamp(round(q.y/.078),-4.,4.);
    let cord=sd_cyl_x(vec3f(q.x-.278,q.y-.078*k,q.z-.044),.686,.035);
    h=U2(h,vec2f(cord,2.));
    for(var i=cz();i<3;i++){
        let a=f32(i);
        let c=vec3f(-.631+a*.682,.318*cos(a*3.14159),.155-.042*a);
        let nucleus=sd_ell(q-c,vec3f(.166,.059,.073));
        h=U2(h,vec2f(nucleus,3.));
    }
    let y=clamp(round((q.y-.039)/.156),-2.,1.)*.156+.039;
    let x=clamp(round((q.x-.19)/.428),-1.,1.)*.428+.19;
    let mito=sd_ell(q-vec3f(x,y,.069),vec3f(.079,.024,.027));
    h=U2(h,vec2f(mito,4.));
    return vec2f(.89*h.x,h.y);
}

fn myofibrils(p:vec3f)->vec2f {
    let spacing=.476-.063*twitch();
    let row=clamp(round(p.y/.367),-1.,1.);
    let coord=vec3f(p.x,p.y-.367*row,p.z+.078*row*row);
    let r=length(coord.yz);
    let k=clamp(round(p.x/spacing),-2.,2.);
    let dx=p.x-k*spacing;
    let cable=max(r-.148,abs(p.x)-2.01*spacing);
    let zdisc=max(r-.162,abs(dx)-.016);
    let band=abs(dx)>.5*spacing-.137;
    var h=U2(vec2f(cable,select(1.,2.,band)),vec2f(zdisc,3.));
    // Paired collars flank the A band; longitudinal tubules link them.
    let collar=sd_torus(vec3f(coord.y,abs(dx)-(.5*spacing-.137),coord.z),.178,.014);
    let link=max(length(vec2f(abs(coord.y)-.116,coord.z-.137))-.012,abs(p.x)-1.96*spacing);
    h=U2(h,vec2f(min(collar,link),4.));
    return h;
}

fn sarcomere(p:vec3f)->vec2f {
    let halfLength=.949-.186*twitch();
    let x=abs(p.x);
    let z=sd_box(vec3f(x-halfLength,p.yz),vec3f(.032,.581,.238),.02);
    let m=sd_box(p,vec3f(.014,.439,.209),.01);
    var h=U2(vec2f(z,1.),vec2f(m,2.));
    let thick=clamp(round(p.y/.27),-1.,1.)*.27;
    let thin=clamp(round((p.y-.135)/.27),-2.,1.)*.27+.135;
    let depth=clamp(round(p.z/.209),-1.,1.)*.209;
    let rod=sd_cyl_x(vec3f(p.x,p.y-thick,p.z-depth),.569,.041);
    let actin=sd_cyl_x(vec3f(x-halfLength+.339,p.y-thin,p.z-depth),.344,.021);
    h=U2(h,vec2f(rod,3.));
    h=U2(h,vec2f(actin,4.));
    let idx=clamp(round(x/.089),2.,6.);
    let reach=.104+.011*sin(2.27*T()+idx);
    let head=sd_cap(vec3f(x-.089*idx,abs(p.y-thick),p.z-depth),vec3f(0.,.03,0.),vec3f(.027-.046*twitch(),reach,0.),.016);
    return U2(h,vec2f(head,5.));
}

fn sdf(p:vec3f,scene:i32)->vec2f {
    if(length(p)>1.39){return vec2f(length(p)-1.34,1.);}
    switch scene {
        case 0:{return belly(p);}
        case 1:{return fascicle(p);}
        case 2:{return fibreCell(p);}
        case 3:{return myofibrils(p);}
        default:{return sarcomere(p);}
    }
}

fn paint(id:i32,p:vec3f,n:vec3f,scene:i32)->Mat {
    let pearl=vec3f(.874,.756,.604);
    let red=vec3f(.539,.058,.043);
    let coral=vec3f(.846,.196,.111);
    let violet=vec3f(.218,.073,.299);
    let teal=vec3f(.046,.515,.479);
    let amber=vec3f(.976,.537,.098);
    let threads=fbm(vec3f(p.x*3.,p.yz*44.));
    var c=red;
    if(scene==0){
        if(id==2){c=pearl;}
        if(id==3){c=coral;}
    }
    if(scene==1){
        c=select(pearl,red,id==2);
        if(id==3){c=vec3f(.91,.42,.268);}
        if(id==4){c=vec3f(.395,.011,.018);}
    }
    if(scene==2){
        let phase=p.x*98./(1.-.079*twitch());
        c=select(coral,red,id==2)*(.864+.159*cos(phase)+.073*cos(phase*2.));
        if(id==3){c=violet;}
        if(id==4){c=amber;}
    }
    if(scene==3){
        c=select(vec3f(.945,.496,.318),red,id==2);
        if(id==3){c=violet;}
        if(id==4){c=teal;}
    }
    if(scene==4){
        c=select(violet,pearl,id==2);
        if(id==3){c=teal;}
        if(id==4){c=coral;}
        if(id==5){c=amber;}
    }
    return matb(c*(.665+.676*threads),.474,.455,select(.146,.044,scene>=3),15.);
}
fn tint(scene:i32)->vec3f {return select(vec3f(.057,.012,.014),vec3f(.013,.031,.048),scene>=3);}
