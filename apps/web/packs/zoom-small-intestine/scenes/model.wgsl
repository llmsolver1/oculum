// Anterior cut through the duodenal sweep, with the head of the pancreas in its concavity.
fn sweep(p:vec3f)->vec2f {
    let bend=sd_cap(p,vec3f(-.61,.39,0.),vec3f(-.59,-.34,0.),.23);
    let top=sd_cone_cap(p,vec3f(-.56,.55,0.),vec3f(.28,.65,0.),.209,.256);
    let low=sd_cap(p,vec3f(-.52,-.53,0.),vec3f(.61,-.58,0.),.209);
    let up=sd_cap(p,vec3f(.59,-.58,0.),vec3f(.85,-.22,.025),.195);
    let gut=smin(smin(bend,top,.226),smin(low,up,.134),.225)+.013*sin(p.y*8.-T());
    let section=max(abs(gut)-.05,p.z-.055);
    let head=sd_ell(p-vec3f(.052,.0,-.077),vec3f(.373,.414,.255));
    let neck=sd_cone_cap(p,vec3f(.18,.09,-.061),vec3f(.97,.241,-.174),.216,.1);
    let lobes=.017*sin(p.x*34.)*cos(p.y*22.)+.012*sin(47.*p.y+13.*p.z);
    var h=U2(vec2f(section,select(1.,2.,gut< -.017)),vec2f(smin(head,neck,.1)+lobes,3.));
    let duct=sd_cap(p,vec3f(.85,.21,-.019),vec3f(.064,.062,.183),.027);
    let turn=sd_cap(p,vec3f(.064,.062,.183),vec3f(-.446,-.1,-.04),.028);
    return U2(h,vec2f(smin(duct,turn,.04),4.));
}

fn bulb(p:vec3f)->vec2f {
    let q=p.yz-vec2f(.148*cos(2.6*p.x),0.);
    let r=length(q);
    let ampulla=.416+.183*exp(-5.*p.x*p.x)+.026*sin(4.*p.x-T());
    let folds=.042*smoothstep(.19,.62,p.x)*cos(32.*p.x);
    let wall=max(abs(r-ampulla-folds)-.074,abs(p.x)-.96);
    let sphincter=sd_torus(vec3f(q.x,p.x+.733,q.y),.33+.022*sin(T()),.186);
    let h=U2(vec2f(wall,1.),vec2f(sphincter,2.));
    return vec2f(max(.73*h.x,p.z-.09),h.y);
}

fn passage(p:vec3f)->vec2f {
    let c=p.xy-vec2f(.17*sin(2.*p.z),.067*cos(3.*p.z));
    let r=length(c);
    let wave=.064*cos(3.*p.z-.88*T());
    let radius=.803+wave+.08*p.z;
    let s=p.z+.073*sin(4.*c.x+2.*c.y);
    let z=s-clamp(round(s/.34),-3.,3.)*.34;
    let fold=length(vec2f(r-radius+.125,z*1.52))-.131;
    let wall=abs(r-radius)-.057;
    return vec2f(.54*max(smin(wall,fold,.058),abs(p.z)-1.11),select(1.,2.,fold<wall));
}

fn outlet(p:vec3f,detail:bool)->vec2f {
    if(detail){
        let q=vec3f(p.x+.035*sin(6.*p.y),p.y,p.z);
        let slit=length(q.xy*vec2f(1.,.51))-.105-.013*sin(T()*1.5);
        let mound=sd_ell(q,vec3f(.92,.836,.466));
        let lumen=max(slit,-p.z-.394);
        let ridge=sd_torus(vec3f(q.x,p.z-.438,q.y*.59),.19,.079);
        let d=smax(smin(mound,ridge,.076),-lumen,.032);
        return vec2f(d*.83,select(1.,2.,slit<.032&&p.z<.48));
    }
    let slab=sd_box(p+vec3f(0.,0.,.31),vec3f(.88,.96,.275),.15);
    let y=p.y+.093*cos(p.x*4.);
    let ledge=length(vec2f(y-clamp(round(y/.48),-1.,1.)*.48,p.z+.05))-.128;
    let bed=smin(slab,max(ledge,abs(p.x)-.827),.1);
    let hood=sd_cone_cap(p,vec3f(0.,.733,.057),vec3f(0.,-.13,.19),.14,.323);
    let hole=sd_cap(p,vec3f(0.,-.26,.59),vec3f(0.,-.07,-.04),.072+.01*sin(T()));
    return vec2f(.8*smax(smin(bed,hood,.14),-hole,.036),select(1.,2.,hood<bed));
}

fn villi(p:vec3f)->vec2f {
    let tile=clamp(round(p.xz/.344),vec2f(-2.,-1.),vec2f(2.,1.));
    let v=hash2(tile+4.);
    let q=vec3f(p.x-.344*tile.x-.04*sin(3.*p.y+v*5.+T()*.5),p.y,p.z-.344*tile.y);
    let high=.408+.39*v;
    let stalk=sd_cone_cap(q,vec3f(0.,-.598,0.),vec3f(0.,high,0.),.159,.117);
    let bed=sd_box(p+vec3f(0.,.691,0.),vec3f(.915,.171,.563),.084);
    let cut=select(-2.,p.z-.018,tile.y>=0.&&tile.x==0.);
    let d=max(stalk,cut);
    let lymph=sd_cap(q,vec3f(0.,-.63,0.),vec3f(0.,high-.094,0.),.036);
    var h=vec2f(smin(d,bed,.064),select(1.,2.,stalk< -.04||bed<d));
    if(tile.x==0.&&tile.y==0.){h=U2(h,vec2f(lymph,3.));}
    return vec2f(.86*h.x,h.y);
}

fn enterocyte(p:vec3f)->vec2f {
    let width=.305+.036*p.y;
    let skin=sd_box(p+vec3f(0.,.066,0.),vec3f(width,.844,.284),.095);
    let face=max(skin,p.z);
    let uv=clamp(round(p.xz/.048),vec2f(-6.,-5.),vec2f(6.,5.));
    let stem=sd_cyl_y(p-vec3f(uv.x*.048,.838,uv.y*.048),.096+.022*hash2(uv),.018);
    var h=U2(vec2f(face,1.),vec2f(stem,2.));
    h=U2(h,vec2f(sd_ell(p-vec3f(-.012,-.459,-.02),vec3f(.186,.267,.18)),3.));
    for(var i=cz();i<6;i++){
        let a=f32(i);
        let q=p-vec3f(.129*cos(3.14*a),.112*a-.029,-.01);
        h=U2(h,vec2f(sd_ell(vec3f(rot(.61*sin(a))*q.xy,q.z),vec3f(.052,.114,.06)),4.));
    }
    return h;
}

fn nucleus(p:vec3f)->vec2f {
    let q=p*vec3f(1.13,1.,1.15);
    let r=length(q);
    let envelope=max(abs(r-.899)-.049,p.z-.14);
    var h=vec2f(envelope,1.);
    h=U2(h,vec2f(sd_sphere(q-vec3f(-.172,.083,-.183),.316),2.));
    for(var j=cz();j<5;j++){
        let a=f32(j)*1.256637;
        let xy=rot(a)*q.xy;
        let loopPath=vec3f(xy.x-.535,xy.y,q.z+.179+.085*sin(12.*xy.y+a+T()*.32));
        let strand=sd_torus(loopPath.xzy,.243+.038*cos(18.*xy.y+a),.057);
        h=U2(h,vec2f(strand,3.));
    }
    return vec2f(.58*h.x,h.y);
}

fn chromatin(p:vec3f)->vec2f {
    let q=vec3f(p.x,p.y-.353*sin(5.*p.x),p.z-.195*cos(4.*p.x+.27*sin(T()*.47)));
    var h=vec2f(max(length(q.yz)-.035,abs(p.x)-1.),1.);
    for(var j=cz();j<5;j++){
        let x=(f32(j)-2.)*.404;
        let c=vec3f(x,.353*sin(5.*x),.195*cos(4.*x+.27*sin(T()*.47)));
        let local=vec3f(rot(x*2.)*(p-c).xy,p.z-c.z);
        h=U2(h,vec2f(sd_ell(local,vec3f(.176,.13,.173)),2.));
        h=U2(h,vec2f(sd_torus(local,.167,.033),1.));
    }
    return vec2f(.5*h.x,h.y);
}

fn spool(p:vec3f)->vec2f {
    let a=atan2(p.z,p.x+.00001);
    let sector=round(a/1.570796)*1.570796;
    let q=rot(-sector)*p.xz;
    let core=sd_ell(vec3f(q-vec2f(.33,0.),abs(p.y)-.186),vec3f(.35,.333,.246));
    // Clip the two turns to 1.75 revolutions. Include endpoints in the
    // distance calculation even when a ray is outside the helical sector.
    var coil=3.;
    for(var i=cz();i<3;i++){
        let angle=clamp(a+6.283185*(f32(i)-1.),-5.497787,5.497787);
        let point=vec3f(.733*cos(angle),.066*angle,.733*sin(angle));
        coil=min(coil,length(p-point)-.123);
    }
    let tether=sd_cap(vec3f(p.x,abs(p.y),select(-p.z,p.z,p.y>=0.)),vec3f(.518,.363,-.518),vec3f(.979,.434,-.058),.108);
    return U2(vec2f(core,2.),vec2f(.79*min(coil,tether),1.));
}

fn duplex(p:vec3f)->vec2f {
    let xy=rot(5.41*p.y-.17*sin(.6*T()))*p.xz;
    let strand=min(length(xy-vec2f(.299,0.)),length(xy+vec2f(.259,.15)))-.061;
    let row=clamp(round(p.y/.11),-8.,8.);
    let st=rot(5.41*row*.11-.17*sin(.6*T()))*p.xz;
    let bar=sd_cap(vec3f(st,p.y-row*.11),vec3f(-.259,-.15,0.),vec3f(.299,0.,0.),.03);
    let id=select(2.,3.,(st.x>0.)==(cos(3.14*row)>0.));
    return U2(vec2f(max(.46*strand,abs(p.y)-.965),1.),vec2f(bar,id));
}

fn ringAtoms(p:vec3f,r:f32,sides:f32,id:f32)->vec2f {
    let stepAngle=6.283185/sides;
    let a=stepAngle*round(atan2(p.y,p.x+.00001)/stepAngle);
    let q=vec3f(rot(-a)*p.xy,p.z);
    let atom=sd_sphere(q-vec3f(r,0.,0.),.102);
    let link=sd_cap(vec3f(q.x,abs(q.y),q.z),vec3f(r,0.,0.),vec3f(r*cos(stepAngle),r*sin(stepAngle),0.),.043);
    return vec2f(min(atom,link),id);
}

fn pairModel(p:vec3f)->vec2f {
    var h=ringAtoms(p-vec3f(-.36,0.,0.),.242,6.,1.);
    h=U2(h,ringAtoms(p-vec3f(-.723,0.,0.),.211,5.,1.));
    h=U2(h,ringAtoms(p-vec3f(.595,0.,0.),.242,6.,2.));
    let q=vec3f(p.x,abs(p.y),p.z);
    h=U2(h,vec2f(sd_cap(q,vec3f(.715,.21,0.),vec3f(.792,.366,0.),.077),2.));
    let dash=length(vec3f(p.x-clamp(round(p.x/.086),-1.,4.)*.086,q.y-.078,p.z))-.025;
    return U2(h,vec2f(dash,3.));
}

fn sdf(p:vec3f,scene:i32)->vec2f {
    if(length(p)>1.78){return vec2f(length(p)-1.72,1.);}
    switch scene {
        case 0:{return sweep(p);}
        case 1:{return bulb(p);}
        case 2:{return passage(p);}
        case 3:{return outlet(p,false);}
        case 4:{return outlet(p,true);}
        case 5:{return villi(p);}
        case 6:{return enterocyte(p);}
        case 7:{return nucleus(p);}
        case 8:{return chromatin(p);}
        case 9:{return spool(p);}
        case 10:{return duplex(p);}
        default:{return pairModel(p);}
    }
}

fn paint(id:i32,p:vec3f,n:vec3f,scene:i32)->Mat {
    let red=vec3f(.63,.13,.083);
    let peach=vec3f(.945,.389,.224);
    let teal=vec3f(.034,.536,.542);
    let gold=vec3f(.982,.577,.122);
    let violet=vec3f(.319,.142,.54);
    var c=select(red,peach,id==2);
    if(scene<5){
        if(id==3){c=vec3f(.831,.444,.16);}
        if(id==4){c=vec3f(.979,.83,.47);}
        if(scene==4){c=select(peach,red,id==2);}
        let fleck=fbm(p*vec3f(17.,24.,16.));
        return matb(c*(.65+.74*fleck),.715,.61,.215,17.);
    }
    if(scene==5){c=select(peach,red,id==2);if(id==3){c=teal;}}
    if(scene==6){c=select(peach,gold,id==2);if(id==3){c=violet;}if(id==4){c=red;}}
    if(scene==7){c=select(violet,red,id==2);if(id==3){c=teal;}}
    if(scene>=8){c=select(teal,gold,id==2);if(id==3){c=select(violet,vec3f(.91,.91,1.),scene==11);}}
    return matb(c*(.84+.32*noise3(p*16.)),.52,.38,select(.21,.045,scene>=8),14.);
}
fn tint(scene:i32)->vec3f {return select(vec3f(.055,.014,.009),vec3f(.021,.024,.062),scene>=7);}
