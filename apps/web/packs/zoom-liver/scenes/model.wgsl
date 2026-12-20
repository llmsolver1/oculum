// Classic lobule. Fold six sectors about the central vein; one portal tract per corner.
fn sector(q:vec2f,step:f32)->vec2f {
    let theta=atan2(q.y,select(q.x,0.000001,abs(q.x)+abs(q.y)<0.000001));
    return rot(-step*round(theta/step))*q;
}
fn duct(q:vec3f,r:f32,h:f32)->f32 {
    return max(abs(length(q.xz)-r)-0.014,abs(q.y)-h);
}
fn lobule(p:vec3f)->vec2f {
    let s=sector(p.xz,1.047198);
    let hex=0.866025*s.x+0.5*abs(s.y)-0.879;
    let r=length(p.xz);
    let corner=s-vec2f(0.866,0.);
    let edge=max(max(hex,0.121-r),0.139-length(corner));
    let slab=max(edge,abs(p.y)-0.364);
    let wave=0.025*sin(10.*r+0.8)*r;
    let a=sector(rot(wave)*p.xz,0.261799);
    let branch=abs(abs(a.y)-0.068+0.042*sin(6.*r+0.7));
    let channel=min(abs(a.y),max(branch,0.495-r));
    let groove=0.014+0.009*r-channel;
    let band=p.y-0.09*round(p.y/0.09);
    let cells=0.006*cos(66.*r)+0.004*cos(band*69.81);
    var d=vec2f((max(slab,groove)-cells)*0.68,1.);
    let flow=length(vec2f(channel,band))-0.013-0.006*r;
    d=U2(d,vec2f(max(flow,slab-0.004)*0.75,2.));
    d=U2(d,vec2f(duct(p,0.118,0.427),3.));
    let c=vec3f(corner.x,p.y,corner.y);
    let bore=min(length(corner+vec2f(0.058,0.))-0.052,
                 length(vec2f(corner.x-0.039,abs(corner.y)-0.056))-0.031);
    d=U2(d,vec2f(max(max(length(corner)-0.146,abs(p.y)-0.36),-bore),4.));
    d=U2(d,vec2f(duct(c+vec3f(0.058,0.,0.),0.054,0.466),5.));
    d=U2(d,vec2f(duct(c-vec3f(0.039,0.,0.058),0.029,0.436),6.));
    return U2(d,vec2f(duct(c-vec3f(0.039,0.,-0.054),0.033,0.48),7.));
}

fn sinusoid(p:vec3f)->vec2f {
    let q=p-vec3f(0.,0.064*sin(p.x*3.),0.);
    let x=q.x-0.428*clamp(round(q.x/0.428),-2.,2.);
    let cell=vec3f(x,abs(q.y)-0.576,q.z);
    var d=vec2f(sd_box(cell,vec3f(0.212,0.217,0.31),0.092),1.);
    d=U2(d,vec2f(sd_ell(cell-vec3f(0.027,0.,0.256),vec3f(0.088,0.095,0.076)),8.));
    let r=length(q.yz);
    let cut=max(abs(q.x)-1.015,min(q.z-0.014,0.191-abs(q.y)));
    let wall=max(abs(r-0.301)-0.022,cut);
    d=U2(d,vec2f(wall,9.));
    let phase=0.33*T();
    let j=round((q.x-phase)/0.532);
    let v=vec3f(rot(0.54+0.24*sin(j*4.+T()))*vec2f(q.x-phase-0.532*j,q.y),q.z);
    d=U2(d,vec2f(max(sd_rbc(v.yxz,0.216),abs(q.x)-1.02),10.));
    let k=q-vec3f(-0.31,-0.209,0.142);
    var macrophage=sd_ell(k,vec3f(0.184,0.113,0.139));
    let arms=sector(k.xz,1.256637);
    macrophage=smin(macrophage,sd_cone_cap(vec3f(arms,k.y),vec3f(0.),vec3f(0.248,0.027,-0.042),0.065,0.018),0.04);
    d=U2(d,vec2f(macrophage,11.));
    d.x*=0.77;
    return d;
}

fn disse(p:vec3f)->vec2f {
    let q=p+vec3f(0.,0.048*sin(3.*p.x+2.*p.z),0.);
    let sheet=sd_box(q-vec3f(0.,0.345,-0.185),vec3f(0.952,0.062,0.452),0.044);
    let a=q.xz+0.019*sin(q.zx*14.);
    let b=a-0.191*round(a/0.191);
    var d=vec2f(smax(sheet,0.059-length(b),0.021),9.);
    let bed=sd_box(q+vec3f(0.,0.466,0.),vec3f(0.962,0.203,0.65),0.104);
    let w=q.xz-vec2f(0.17+0.042*sin(2.*T()+q.x*3.),0.05)*(q.y+0.287);
    let j=clamp(round(w/0.104),vec2f(-8.,-5.),vec2f(8.,5.));
    let h=0.182*hash2(j+12.)-0.145;
    let c=vec3f(w-0.104*j,q.y);
    let finger=sd_cone_cap(c,vec3f(0.,0.,-0.293),vec3f(0.,0.,h),0.041,0.026);
    d=U2(d,vec2f(bed,1.));
    d=U2(d,vec2f(finger,12.));
    let v=q-vec3f(-0.42,0.117,0.109);
    let arms=sector(v.xz,1.256637);
    let star=sd_cone_cap(vec3f(arms,v.y),vec3f(0.),vec3f(0.411,0.024,0.058),0.078,0.018);
    let body=sd_ell(v,vec3f(0.247,0.132,0.193));
    d=U2(d,vec2f(smin(body,star,0.054),13.));
    let drop=vec3f(abs(v.x)-0.074,v.y-0.044,v.z-0.126);
    d=U2(d,vec2f(length(drop)-0.071,14.));
    d.x*=0.71;
    return d;
}

// Exposed polygonal cell. The diagonal face is a section through the cytoplasm.
fn hepatocyte(p:vec3f)->vec2f {
    let a=abs(p);
    let plane=p.z+0.23*p.y-0.173;
    let facets=max(max(dot(a,vec3f(0.79,0.57,0.21))-0.865,dot(a,vec3f(0.32,0.68,0.66))-0.9),a.x-0.909);
    let cell=smax(facets,sd_box(p,vec3f(0.956,0.817,0.751),0.23),0.105);
    var d=vec2f(max(cell,plane*0.97),select(1.,15.,cell>plane-0.021));
    let q=p-vec3f(-0.149,0.048,0.108);
    d=U2(d,vec2f(length(q)-0.308,8.));
    d=U2(d,vec2f(length(q-vec3f(-0.058,0.084,0.236))-0.093,16.));
    let r=length(q.xy+0.037*sin(q.yx*10.));
    let u=r-clamp(round(r/0.068),5.,8.)*0.068;
    let cisterna=max(length(vec2f(u,0.43*(plane-0.005)))-0.021,q.x+0.18*q.y);
    d=U2(d,vec2f(max(cisterna*0.65,cell+0.024),17.));
    let j=round((p.xy+0.08)/0.306);
    let f=hash2(j+4.);
    let b=rot(f*5.)*(p.xy+0.08-j*0.306);
    let mito=sd_ell(vec3f(b.x,b.y+0.024*cos(b.x*22.),plane),vec3f(0.119,0.058,0.071));
    let pool=length(p.xy-vec2f(0.402,0.152));
    d=U2(d,vec2f(max(max(mito*0.68,cell+0.021),0.27-pool),18.));
    let g=p.xy+0.014*sin(p.yx*42.);
    let bead=length(vec3f(g-0.072*round(g/0.072),plane-0.021))-0.034;
    d=U2(d,vec2f(max(bead*0.58,pool-0.253),19.));
    return d;
}

// Rosette of beta particles, with a second tier behind the outer wreath.
fn rosette(p:vec3f)->vec2f {
    let q=p+vec3f(0.,0.,0.018*sin(p.x*4.+T()));
    let a=sector(q.xy,0.785398);
    let b=sector(rot(0.41)*q.xy,1.047198);
    let rim=length(vec3f(a-vec2f(0.69,0.),q.z-0.07*sin(8.*q.x)))-0.277;
    let crown=length(vec3f(b-vec2f(0.419,0.),abs(q.z)-0.327))-0.235;
    let core=length(q)-0.342;
    let grain=0.017*sin(38.*q.x)*cos(34.*q.y)*sin(37.*q.z);
    let surface=min(rim,crown);
    return vec2f((min(core,surface)+grain)*0.56,select(19.,20.,core<surface));
}

// Beaded glucan paths. Project onto a segment and snap to the nearest residue.
fn glucan(p:vec3f,a:vec3f,b:vec3f,count:f32)->f32 {
    let v=b-a;
    let t=sat(dot(p-a,v)/dot(v,v));
    let u=p-a;
    let bead=length(u-v*(round(t*count)/count))-0.047;
    return min(bead,length(u-v*t)-0.024);
}
fn beta_particle(p:vec3f)->vec2f {
    let a=sector(p.xy,0.785398);
    let q=vec3f(a,p.z);
    let fork=vec3f(0.402,0.,0.029);
    let inner=glucan(q,vec3f(0.089,0.,0.),fork,4.);
    let v=vec3f(q.x,abs(q.y),q.z);
    let joint=vec3f(0.65,0.136,0.123);
    let arm=glucan(v,fork,joint,4.);
    let stem=glucan(v,joint,vec3f(0.937,0.297,0.046),4.);
    let tip=vec3f(0.81,0.062,0.424+0.016*sin(T()*1.3));
    let outer=glucan(v,joint,tip,4.);
    let back=glucan(v,fork,vec3f(0.721,0.183,-0.343),6.);
    var d=vec2f(min(min(inner,arm),min(back,stem)),21.);
    d=U2(d,vec2f(outer,22.));
    d=U2(d,vec2f(min(length(q-fork),length(v-joint))-0.062,23.));
    d=U2(d,vec2f(length(p)-0.173,24.));
    let axial=vec3f(a.x,abs(a.y),abs(q.z));
    d=U2(d,vec2f(glucan(axial,vec3f(0.058,0.,0.116),vec3f(0.295,0.079,0.629),7.),21.));
    return d;
}

// A connectivity diagram. Rings are deliberately flattened; hydrogens and
// hydroxyls are omitted. The rising arm attaches via the exocyclic C6.
fn sugar(p:vec3f)->vec2f {
    let a=sector(p.xy,1.047198);
    let carbon=length(vec3f(a.x-0.214,a.y,p.z))-0.054;
    let wire=sd_cap(vec3f(a.x,abs(a.y),p.z),vec3f(0.214,0.,0.),vec3f(0.107,0.18533,0.),0.027);
    let oxygen=length(p-vec3f(0.107,0.18533,0.))-0.061;
    return U2(vec2f(min(carbon,wire),25.),vec2f(oxygen,26.));
}
fn branch_point(p:vec3f)->vec2f {
    let q=p+vec3f(0.,0.36,0.);
    let f=clamp(round(q.x/0.697),-1.,1.);
    var d=sugar(q-vec3f(0.697*f,0.,0.));
    let x=abs(q.x);
    let link=sd_cap(vec3f(x,q.yz),vec3f(0.21,0.,0.),vec3f(0.487,0.,0.),0.031);
    d=U2(d,vec2f(link,25.));
    d=U2(d,vec2f(length(vec3f(x-0.3485,q.yz))-0.071,27.));
    let c5=vec3f(-0.107,0.18533,0.);
    let c6=vec3f(-0.185,0.371,0.069);
    let o=vec3f(-0.104,0.552,0.11);
    let c1=vec3f(-0.104,0.742,0.11);
    let upper=q-c1-vec3f(0.,0.214,0.);
    let tilted=rot(0.25+0.054*sin(T()))*upper.xz;
    d=U2(d,sugar(vec3f(-upper.y,tilted.x,tilted.y)));
    let stalk=min(sd_cap(q,c5,c6,0.03),min(sd_cap(q,c6,o,0.03),sd_cap(q,o,c1,0.03)));
    d=U2(d,vec2f(min(stalk,length(q-c6)-0.059),28.));
    return U2(d,vec2f(length(q-o)-0.077,29.));
}

fn sdf(p:vec3f,scene:i32)->vec2f {
    let bound=length(p)-1.39;
    if bound>0.08 {return vec2f(bound,1.);}
    switch scene {
        case 0:{return lobule(p);}
        case 1:{return sinusoid(p);}
        case 2:{return disse(p);}
        case 3:{return hepatocyte(p);}
        case 4:{return rosette(p);}
        case 5:{return beta_particle(p);}
        default:{return branch_point(p);}
    }
}
fn paint(id:i32,p:vec3f,n:vec3f,scene:i32)->Mat {
    let stain=0.7+0.5*fbm(12.*p);
    switch id {
        case 1:{
            let fleck=fbm(41.*p);
            return matb(mix(vec3f(0.412,0.079,0.048),vec3f(0.97,0.418,0.197),fleck)*stain,0.36,0.57,0.28,24.);
        }
        case 2:{
            let pulse=0.86+0.24*cos(32.*length(p.xz)+T()*4.);
            return matb(vec3f(0.29,0.043,0.081)*pulse,0.59,0.42,0.1,19.);
        }
        case 3,5,9:{return mat(vec3f(0.23,0.41,0.57)*stain,0.56,0.45);}
        case 4,12,25:{return matb(vec3f(0.93,0.578,0.32)*stain,0.46,0.43,0.13,18.);}
        case 6,10,26:{return matb(vec3f(0.68,0.037,0.026)*stain,0.61,0.46,0.12,15.);}
        case 7,13,22:{return mat(vec3f(0.18,0.59,0.326)*stain,0.47,0.45);}
        case 8,24:{return matb(vec3f(0.294,0.124,0.352)*stain,0.48,0.47,0.24,21.);}
        case 11,17,27:{return mat(vec3f(0.154,0.61,0.64)*stain,0.5,0.4);}
        case 15,18,28:{
            let fold=select(1.,0.85+0.15*sin(122.*p.x+12.*p.y),id==18);
            return matb(vec3f(0.74,0.135,0.056)*fold*stain,0.52,0.37,0.2,22.);
        }
        case 16:{return mat(vec3f(0.613,0.22,0.416),0.48,0.42);}
        case 19,20:{
            let hue=select(vec3f(1.,0.587,0.134),vec3f(0.97,0.316,0.063),id==20);
            return matb(hue*stain*(1.+0.068*sin(T()*1.8+p.x*13.)),0.46,0.51,0.35,27.);
        }
        case 21:{return matb(vec3f(0.978,0.538,0.173)*stain,0.45,0.44,0.09,15.);}
        default:{return Mat(vec3f(1.,0.77,0.165),0.58,0.4,0.09,0.12,18.);}
    }
}
fn tint(scene:i32)->vec3f {
    return select(vec3f(0.075,0.028,0.021),vec3f(0.027,0.034,0.073),scene>=4);
}
