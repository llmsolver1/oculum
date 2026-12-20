// Longitudinal folds converge on the muscular outlet.
fn stomachCavity(p:vec3f)->vec2f {
    let c=p.xy-vec2f(.11*sin(2.*p.z),.075*cos(3.*p.z));
    let a=atan2(c.y,c.x+.00001);
    let wave=sin(4.*p.z-T()*.65);
    let r=length(c*vec2f(.91,1.08));
    let flute=sin(11.*a+1.3*sin(3.*p.z+2.*a)+.6*wave);
    let width=.52+.28*clamp(p.z+.35,-.65,1.)+.04*wave;
    let wall=abs(r-width-.067*flute-.024*cos(5.*a-4.*p.z))-.085;
    let body=max(wall,abs(p.z)-.94);
    let ring=sd_torus(vec3f(c.x,p.z+.91,c.y),.26+.02*wave,.152);
    return vec2f(.46*smin(body,ring,.07),select(1.,2.,ring<body));
}

fn ruga(p:vec3f)->vec2f {
    let x=p.x+.055*sin(4.*p.z+T()*.42);
    let crest=.43*exp(-9.*x*x)+.12*cos(9.*x)-.05;
    let base=sd_box(p-vec3f(0.,-.26,0.),vec3f(.98,.86,.63),.09);
    let depth=crest-p.y;
    let d=max(base,max(-depth*.43,-p.y-.62));
    let v=vec3f(x,p.y+.21+.045*sin(p.z*6.),p.z);
    let vessel=length(v.xy)-.067-.004*sin(T()*6.);
    return vec2f(d,select(select(2.,1.,depth<.18),3.,vessel<0.));
}

fn pits(p:vec3f)->vec2f {
    let tile=round(p.xz/.45);
    let q=p.xz-.45*tile;
    let radius=length(q)+.009*sin(p.y*18.+tile.x);
    let rim=.091+.08*smoothstep(.03,.33,p.y);
    let slab=sd_box(p+vec3f(0.,.09,0.),vec3f(.98,.46,.74),.08);
    let pit=max(radius-rim,-p.y-.46);
    let d=smax(slab,-pit,.083);
    return vec2f(.8*d,select(1.,2.,radius<rim+.035&&p.y<.34));
}

fn gland(p:vec3f)->vec2f {
    let x=abs(p.x+.022*sin(9.*p.y));
    let fork=.12+.19*smoothstep(-.15,.42,-p.y);
    let tube=length(vec2f(x-fork,p.z));
    let mouth=length(p.xz);
    let dist=mix(tube,mouth,smoothstep(.06,.38,p.y));
    let row=round(8.*p.y);
    let bead=.019*cos(50.265*p.y);
    let thick=.196+bead+.038*smoothstep(.52,.9,p.y);
    let d=max(max(dist-thick,.054-dist),max(p.z,abs(p.y)-.92));
    let id=select(select(2.,3.,row< -3.),1.,row>3.);
    let bulge=sd_ell(vec3f(x-fork-.16,p.y-clamp(round(p.y/.27),-1.,1.)*.27,p.z),vec3f(.134,.13,.17));
    return U2(vec2f(.53*d,id),vec2f(max(p.z-.022,bulge),2.));
}

fn parietal(p:vec3f)->vec2f {
    let shell=sd_ell(p,vec3f(.89,.84,.71));
    let cut=max(shell,p.z);
    let q=vec3f(p.x+.06*sin(8.*p.y),p.y,p.z);
    let main=sd_cap(q,vec3f(.17,.95,0.),vec3f(.17,-.41,0.),.09);
    let side=sd_cap(p,vec3f(.11,.38,0.),vec3f(-.54,.18,0.),.068);
    let branch=smin(main,side,.1);
    var h=vec2f(max(cut,-branch),select(1.,2.,branch<.045));
    h=U2(h,vec2f(sd_ell(p-vec3f(-.27,-.23,-.04),vec3f(.26,.244,.21)),3.));
    for(var i=cz();i<9;i++){
        let a=f32(i)*.67+.26;
        let local=rot(a)*p.xy-vec2f(.666+.053*sin(5.*a),0.);
        let m=vec3f(rot(.42*sin(3.*a))*local,p.z+.025);
        h=U2(h,vec2f(sd_ell(m,vec3f(.073,.15,.077)),4.));
    }
    return h;
}

fn canal(p:vec3f)->vec2f {
    let q=vec3f(p.x+.105*sin(3.3*p.y),p.y,p.z);
    let r=length(q.xz);
    let a=atan2(q.z,q.x+.00001);
    let y=clamp(round(p.y/.15),-5.,5.);
    let b=round((a+.15*y)*3.81972)/3.81972-.15*y;
    let local=rot(-b)*q.xz;
    let brush=sd_cap(vec3f(local,p.y-y*.15),vec3f(.39+.055*sin(y*2.+b*4.),0.,.024),vec3f(.65,0.,0.),.052);
    let sleeve=max(abs(r-.73)-.095,abs(p.y)-.89);
    let h=U2(vec2f(sleeve,1.),vec2f(brush,2.));
    return vec2f(max(p.z,.73*h.x),h.y);
}

fn finger(p:vec3f)->vec2f {
    let q=p-vec3f(.048*sin(p.y*2.),0.,0.);
    let skin=sd_cap(q,vec3f(0.,-.93,0.),vec3f(0.,.61,0.),.305);
    let window=min(q.z,.24-p.y);
    var h=vec2f(max(abs(skin+.024)-.024,window),1.);
    let row=clamp(round(p.y/.19),-4.,3.);
    let a=atan2(q.z,q.x+.00001)+row*.23;
    let local=rot(-round(a*2.22817)/2.22817+row*.23)*q.xz;
    let pump=sd_ell(vec3f(local-vec2f(.278,0.),p.y-row*.19),vec3f(.09,.043,.059));
    h=U2(h,vec2f(max(pump,window),2.));
    let b=clamp(round(q.x/.077),-2.,2.);
    return U2(h,vec2f(sd_cyl_y(vec3f(q.x-.077*b,q.y+.12,q.z),.79,.026),3.));
}

fn acidPump(p:vec3f)->vec2f {
    let sheet=sd_cyl_y(p-vec3f(0.,.29,0.),.23,.94);
    var h=vec2f(max(sheet,.43-length(p.xz)),1.);
    let shift=.048*sin(T()*1.7);
    for(var j=cz();j<10;j++){
        let a=f32(j)*.628319;
        let q=rot(a)*p.xz;
        let helix=sd_cap(vec3f(q,p.y),vec3f(.19+shift,.062,-.14),vec3f(.32,-.05,.64+.063*cos(a*3.)),.094);
        h=U2(h,vec2f(helix,2.));
    }
    let lobe=sd_ell(p-vec3f(-.22+shift,-.39,0.),vec3f(.383,.5,.34));
    let hinge=sd_ell(p-vec3f(.23,-.24,.07),vec3f(.294,.38,.31));
    let beta=sd_cap(p,vec3f(.435,-.07,0.),vec3f(.53,.61,0.),.092);
    h=U2(h,vec2f(smin(lobe,hinge,.16),2.));
    return U2(h,vec2f(smin(beta,sd_ell(p-vec3f(.52,.694,0.),vec3f(.257,.21,.23)),.11),3.));
}

fn potassium(p:vec3f,site:bool)->vec2f {
    var h=vec2f(length(p)-select(.30,.206,site),1.);
    for(var i=cz();i<6;i++){
        let a=f32(i)*1.047198+select(.09*sin(T()+f32(i)),.0,site);
        let q=vec3f(rot(a)*p.xy,p.z-.14*cos(3.*a));
        if(site){
            let arm=sd_cap(q,vec3f(.425,0.,0.),vec3f(.9,.19,-.31),.094);
            h=U2(h,vec2f(arm,2.));
            h=U2(h,vec2f(length(q-vec3f(.376,0.,0.))-.128,3.));
        }else{
            h=U2(h,vec2f(length(q-vec3f(.615,0.,0.))-.163,2.));
            h=U2(h,vec2f(length(vec3f(q.x-.757,abs(q.y)-.14,q.z))-.091,3.));
        }
    }
    return h;
}

fn sdf(p:vec3f,scene:i32)->vec2f {
    if(length(p)>1.65){return vec2f(length(p)-1.57,1.);}
    switch scene {
        case 0:{return stomachCavity(p);}
        case 1:{return ruga(p);}
        case 2:{return pits(p);}
        case 3:{return gland(p);}
        case 4:{return parietal(p);}
        case 5:{return canal(p);}
        case 6:{return finger(p);}
        case 7:{return acidPump(p);}
        case 8:{return potassium(p,true);}
        default:{return potassium(p,false);}
    }
}

fn paint(id:i32,p:vec3f,n:vec3f,scene:i32)->Mat {
    let grain=fbm(p*vec3f(19.,23.,7.));
    let rose=vec3f(.76,.19,.143);
    let gold=vec3f(.97,.48,.116);
    let aqua=vec3f(.054,.48,.51);
    let plum=vec3f(.26,.093,.37);
    var c=rose;
    if(scene<3){
        if(id==2){c=select(vec3f(.42,.047,.05),vec3f(.96,.57,.37),scene==1);}
        if(id==3){c=vec3f(.34,.012,.02);}
        if(scene==0){c*=.6+.4*smoothstep(-.9,.8,p.z);}
        return matb(c*(.62+.69*grain),.77,.68,.19,19.);
    }
    if(scene==3){c=select(vec3f(.95,.62,.34),rose,id==2);if(id==3){c=plum;}}
    if(scene==4){
        c=select(vec3f(.84,.34,.27),gold,id==2);
        if(id==3){c=plum;}
        if(id==4){c=vec3f(.69,.069,.023)*(.8+.21*cos(101.*length(p.xy)));}
    }
    if(scene==5&&id==2){c=vec3f(.98,.45,.22);}
    if(scene>=6){c=select(vec3f(.74,.32,.19),aqua,id==2);if(id==3){c=gold;}}
    if(scene>=8){
        c=select(vec3f(.54,.22,.93),select(rose,aqua,scene==8),id==2);
        if(id==3){c=select(vec3f(.9,.92,1.),vec3f(.96,.066,.038),scene==8);}
        return matb(c,.64,.26,.035,8.);
    }
    return matb(c*(.74+.55*grain),.48,.5,.23,13.);
}
fn tint(scene:i32)->vec3f {return select(vec3f(.07,.012,.018),vec3f(.014,.036,.058),scene>=6);}
