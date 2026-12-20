// Hearing. One slowed oscillator, with spatial phase along the canal and cochlea.
fn ear(p:vec3f)->vec2f {
    let q = vec3f(p.x - 0.13*p.y,p.y,p.z);
    let rim = length(q.xy*vec2f(1.48-0.24*q.y,0.94));
    var skin = sd_ell(q+vec3f(0,0,0.09),vec3f(0.61,0.97,0.26));
    skin = smax(skin,-sd_ell(q-vec3f(-0.09,0,0.21),vec3f(0.43,0.56,0.39)),0.09);
    skin = smin(skin,sd_ell(q+vec3f(0.1,0.79,0),vec3f(0.31,0.3,0.19)),0.12);
    let helix = max(length(vec2f(rim-0.84,q.z-0.09))-0.115,max(-q.y-0.61,-q.x-0.35-q.y*0.52));
    let fold = sd_cap(q,vec3f(0.13,-0.41,0.12),vec3f(0.33,0.18,0.16),0.094);
    var fork = sd_cone_cap(q,vec3f(0.33,0.18,0.16),vec3f(0.04,0.65,0.17),0.096,0.05);
    fork = smin(fork,sd_cap(q,vec3f(0.3,0.24,0.15),vec3f(-0.12,0.37,0.13),0.067),0.05);
    let ridge = smin(fold,fork,0.07);
    skin = smin(skin,sd_ell(q-vec3f(-0.41,-0.13,0.14),vec3f(0.14,0.22,0.16)),0.06);
    let hole = length(q.xy+vec2f(0.18,0.14))-0.139;
    skin = smax(skin,-hole,0.055);
    var id = select(1.,2.,helix<skin);
    id = select(id,3.,ridge<min(skin,helix));
    let d = smin(smin(skin,helix,0.084),ridge,0.07);
    let tube = max(abs(hole)-0.043,abs(q.z+0.38)-0.24);
    return U2(vec2f(d*0.69,id),vec2f(tube*0.9,4));
}

fn meatus(p:vec3f,w:f32)->vec2f {
    let x = p.x;
    let a = p.y+0.081*sin(4.*x);
    let r = length(vec2f(a,p.z+0.04*cos(3.*x)));
    let lumen = 0.245+0.055*cos(3.9*x+2.)+0.16*max(-x-0.6,0.);
    let end = x-0.91-0.29*a;
    let cut = max(max(-1.06-x,end),p.z-0.055);
    let wall = max(abs(r-lumen-0.093)-0.097,cut);
    var h = vec2f(wall*0.76,select(5.,4.,r<lumen+0.054 || x< -0.39));
    h = U2(h,vec2f(0.72*max(abs(end-0.05*w*(1.-sat(r/0.3)))-0.016,r-0.32),6));
    let front = fract((x+1.06)*2.1-T()*0.84)-0.5;
    let rings = max(length(vec2f(front/2.1,r-0.135))-0.012,abs(x+0.09)-0.94);
    return U2(h,vec2f(rings*0.76,7));
}

fn drum(p:vec3f,w:f32,detail:bool)->vec2f {
    let q = vec3f(p.xy,p.z+0.18*p.x);
    let r = length(q.xy*vec2f(1.1,1.));
    let u = length(q.xy+vec2f(0.01,0.115));
    let depth = (0.32+0.085*w)*(1.-sat(u));
    if detail {
        // A radial wedge, viewed from the middle ear.
        let v = vec3f(p.x,p.y,p.z-0.28*p.y-0.19*abs(p.x)-0.079*w);
        let sheet = max(abs(v.z+0.084)-0.06,length(v.xy)-0.97);
        let tip = sd_ell(v+vec3f(0,0.12,-0.046),vec3f(0.205,0.22,0.16));
        let shaft = sd_cone_cap(v,vec3f(0,-0.08,0.06),vec3f(0.16,0.98,0.11),0.13,0.19);
        let ray = v.xy+vec2f(0,0.12);
        let fan = vec3f(rot(round(atan2(ray.x,select(ray.y,0.00001,abs(ray.y)<0.00001))*4.)*0.25)*ray,v.z);
        let fibre = max(length(vec2f(fan.x,fan.z+0.025))-0.017,length(v.xy)-0.94);
        return U2(U2(vec2f(sheet,6),vec2f(fibre,10)),U2(vec2f(tip,9),vec2f(shaft,11)))*vec2f(0.73,1);
    }
    let sheet = max(abs(q.z+depth)-0.022,r-0.965);
    let ring = length(vec2f(r-0.955,q.z))-0.069;
    let handle = sd_cone_cap(vec3f(q.xy,q.z+depth),vec3f(-0.01,-0.115,0.008),vec3f(0.14,0.645,0.016),0.041,0.078);
    var h = U2(vec2f(sheet,6),vec2f(ring,8));
    h = U2(h,vec2f(handle,11));
    return U2(h,vec2f(length(vec2f(u,q.z+depth-0.028))-0.073,9))*vec2f(0.74,1);
}

fn bones(p:vec3f,w:f32,scene:i32)->vec2f {
    let v = vec3f(p.xy,p.z+0.09*w*(0.5-p.y));
    if scene==4 {
        let q = v+vec3f(0.25,0,0);
        let head = sd_ell(q-vec3f(0.06,0.62,0),vec3f(0.285,0.342,0.25));
        let neck = sd_cone_cap(q,vec3f(0.04,0.51,0),vec3f(-0.12,0.14,0.04),0.17,0.114);
        let spur = sd_cone_cap(q,vec3f(-0.1,0.19,0.04),vec3f(-0.44,0.23,0.11),0.105,0.031);
        let shaft = sd_cone_cap(q,vec3f(-0.12,0.17,0.04),vec3f(0.15,-0.93,0.19),0.119,0.057);
        let body = sd_ell(q-vec3f(0.549,0.58,-0.09),vec3f(0.225,0.26,0.245));
        return U2(vec2f(body,13),vec2f(smin(smin(neck,spur,0.076),smin(head,shaft,0.05),0.095),select(11.,12.,q.y>0.32)));
    }
    let head = sd_ell(v-vec3f(-0.21,0.52,0),vec3f(0.36,0.34,0.25));
    let shortArm = sd_cone_cap(v,vec3f(-0.06,0.56,0),vec3f(0.76,0.43,-0.19),0.255,0.063);
    let longArm = sd_cone_cap(v,vec3f(-0.1,0.4,0),vec3f(0.14,-0.68,0.06),0.177,0.069);
    let bend = sd_cap(v,vec3f(0.14,-0.68,0.06),vec3f(0.32,-0.71,0.11),0.059);
    let joint = sd_ell(v-vec3f(0.35,-0.71,0.11),vec3f(0.06,0.11,0.114));
    let d = smin(smin(head,shortArm,0.1),smin(longArm,bend,0.05),0.14);
    let h = U2(vec2f(d,select(13.,14.,v.y<0.24)),vec2f(joint,15));
    return U2(h,vec2f(sd_ell(v+vec3f(0.79,-0.53,0),vec3f(0.246,0.284,0.216)),12));
}

fn stirrup(p:vec3f,w:f32,window:bool)->vec2f {
    if window {
        let r = length(p.xy*vec2f(0.94,1.8));
        let wall = max(sd_box(p,vec3f(1.04,0.88,0.18),0.15),(0.85-r)*0.55);
        let rim = length(vec2f((r-0.77)*0.63,p.z+0.04*w))-0.079;
        let plate = max((r-0.707)*0.55,abs(p.z+0.084*w)-0.091);
        return U2(vec2f(wall,5),U2(vec2f(rim,18),vec2f(plate,17)));
    }
    let q = p-vec3f(0.073*w,0,0);
    let plate = sd_ell(q-vec3f(0.63,0,0),vec3f(0.107,0.79,0.36));
    let head = sd_ell(q+vec3f(0.79,0,0),vec3f(0.196,0.235,0.19));
    let v = vec3f(q.x,abs(q.y+0.057*sin(3.*q.x)),q.z);
    let arc = sd_cone_cap(v,vec3f(-0.73,0.07,0),vec3f(-0.19,0.457,0),0.131,0.091);
    let leg = sd_cone_cap(v,vec3f(-0.19,0.457,0),vec3f(0.62,0.61,0),0.091,0.122);
    return U2(vec2f(plate,17),vec2f(smin(head,smin(arc,leg,0.15),0.07),select(16.,15.,q.x< -0.65)));
}

// Two and a half turns. Clamp both polar seams with explicit end caps.
fn snail(p:vec3f)->vec2f {
    let rho = length(p.xy);
    let a = atan2(p.y,select(p.x,0.00001,abs(p.x)<0.00001));
    var h = vec2f(length(p-vec3f(-0.87,0,-0.36))-0.215,19);
    h = U2(h,vec2f(length(p-vec3f(0.12,0,0.39))-0.111,19));
    for(var i=cz();i<3;i++){
        let t = (a+3.141593)/6.283185+f32(i);
        if t<2.5 {
            let v = vec2f(rho-0.87+0.3*t,p.z+0.36-0.3*t);
            let rad = 0.215-0.041*t;
            let d = length(v)-rad;
            let band = abs(v.x)-0.03;
            h = U2(h,vec2f(d*0.85,select(19.,20.,band<0. && v.y>0.)));
        }
    }
    let nerve = sd_cone_cap(p,vec3f(0,0,0.04),vec3f(0.67,-0.48,-0.81),0.14,0.172);
    return U2(h,vec2f(nerve,21));
}

fn duct(p:vec3f,w:f32)->vec2f {
    let q = vec3f(p.x-0.16*p.z*p.z,p.y,p.z);
    let r = length(q.xy*vec2f(1.,1.16));
    let cap = abs(q.z)-0.46;
    let shell = max(abs(r-0.947)-0.089,cap);
    let bm = q.y+0.166-0.041*w*(1.-sat(q.x*q.x));
    let roof = q.y-0.36*q.x-0.083;
    let wedge = max(-bm,roof);
    let inside = max(cap,r-0.9);
    var h = vec2f(shell,19);
    h = U2(h,vec2f(max(inside,abs(bm)-0.028),25));
    h = U2(h,vec2f(max(inside,abs(roof)-0.017),26));
    let fluid = max(inside,cap+0.098);
    h = U2(h,vec2f(fluid,select(select(24.,22.,roof>0.),23.,wedge<0.)));
    let ridge = sd_box(vec3f(q.x-0.19,bm-0.049,q.z),vec3f(0.195,0.063,0.448),0.052);
    return U2(h,vec2f(ridge,27))*vec2f(0.77,1);
}

fn waveSheet(p:vec3f)->vec2f {
    let width = 0.35+0.143*p.x;
    let dy = 0.22*sin(8.*p.x-4.*T())*exp(-3.8*(p.x-0.17)*(p.x-0.17));
    let q = vec3f(p.x,p.y-dy*(1.-sat(p.z*p.z/(width*width+0.005))),p.z);
    let edge = abs(p.z)-width;
    let sheet = max(max(abs(q.y)-0.034,edge),abs(p.x)-1.);
    let rail = length(vec2f(edge,p.y))-0.073;
    let organ = sd_box(q-vec3f(0,0.08,0),vec3f(0.99,0.078,0.107),0.049);
    let h = U2(vec2f(sheet,25),vec2f(organ,27));
    return U2(h*vec2f(0.42,1),vec2f(max(rail,abs(p.x)-1.01)*0.94,28));
}

fn corti(p:vec3f,w:f32)->vec2f {
    let q = p-vec3f(0,0.047*w,0);
    let z = q.z-0.28*clamp(round(q.z/0.28),-1.,1.);
    let base = sd_box(q+vec3f(0,0.44,0),vec3f(1.04,0.062,0.47),0.047);
    let roof = sd_ell(p-vec3f(-0.04+0.047*w,0.54,0),vec3f(1.03,0.16,0.56));
    var h = U2(vec2f(base,25),vec2f(roof,29));
    let pillar = sd_cone_cap(vec3f(abs(q.x+0.21),q.y,z),vec3f(0.206,-0.37,0),vec3f(0,0.233,0),0.074,0.046);
    h = U2(h,vec2f(pillar,30));
    let inner = sd_ell(vec3f(q.x+0.58-0.13*q.y,q.y-0.014,z),vec3f(0.161,0.305,0.13));
    let x = q.x-0.133-0.25*clamp(round((q.x-0.133)/0.25),0.,2.);
    let outer = sd_cap(vec3f(x,q.y,z),vec3f(0.07,-0.191,0),vec3f(0,0.196,0),0.092);
    let cup = sd_cone_cap(vec3f(x,q.y,z),vec3f(0.039,-0.36,0),vec3f(0.07,-0.205,0),0.11,0.068);
    h = U2(h,vec2f(inner,31));
    h = U2(h,vec2f(outer,32));
    h = U2(h,vec2f(cup,30));
    let tuft = sd_cap(vec3f(select(x,q.x+0.55,q.x<0.),q.y,z),vec3f(0,0.26,0),vec3f(0.037*w,select(0.433,0.351,q.x<0.),0),0.031);
    return U2(h,vec2f(tuft,33));
}

fn receptor(p:vec3f,w:f32)->vec2f {
    let q = vec3f(p.x-0.09*p.y,p.y,p.z);
    let body = sd_ell(q+vec3f(0,0.172,0),vec3f(0.39,0.655,0.355));
    let neck = sd_cone_cap(q,vec3f(0,0.15,0),vec3f(0,0.53,0),0.31,0.247);
    let cut = max(smin(body,neck,0.1),max(q.y-0.538,min(q.z-0.029,q.x+0.17)));
    var h = vec2f(cut,31);
    h = U2(h,vec2f(sd_ell(q+vec3f(0,0.283,0),vec3f(0.204,0.225,0.194)),34));
    let x = q.x-0.066*clamp(round(q.x/0.066),-3.,3.);
    let row = clamp(round(q.z/0.066),-1.,1.);
    let tuft = sd_cap(vec3f(x,q.y,q.z-row*0.066),vec3f(0,0.535,0),vec3f(0,0.831-0.083*row,-0.041*w),0.023);
    h = U2(h,vec2f(tuft,33));
    let axon = sd_cone_cap(vec3f(abs(p.x),p.y,p.z),vec3f(0.62,-1.03,-0.13),vec3f(0.246,-0.716,0),0.048,0.113);
    let bouton = sd_ell(q-vec3f(0.127,-0.636,0),vec3f(0.049,0.048,0.056));
    return U2(U2(h,vec2f(axon,21)),vec2f(bouton,35));
}

fn bundle(p:vec3f,w:f32)->vec2f {
    let x = p.x-0.18*clamp(round(p.x/0.18),-4.,4.);
    let base = sd_ell(p+vec3f(0,0.796,0),vec3f(1.,0.177,0.579));
    var h = vec2f(base,36);
    let q = vec3f(x,p.y,p.z+0.109*w*(p.y+0.68)-0.12*p.x*p.x);
    for(var i=cz();i<3;i++){
        let z = 0.247*(1.-f32(i));
        let y = 0.16+0.36*f32(i)-0.112*p.x*p.x;
        let rod = sd_cone_cap(q,vec3f(0,-0.7,z),vec3f(0,y,z),0.05,0.081);
        h = U2(h,vec2f(rod,select(33.,37.,i==2)));
        if i<2 {
            let link = sd_cap(q,vec3f(0,y+0.068,z-0.03),vec3f(0,y+0.213,z-0.18),0.012);
            h = U2(h,vec2f(link,38));
        }
    }
    return h*vec2f(0.87,1);
}

fn processCut(p:vec3f,w:f32)->vec2f {
    let q = vec3f(p.x-0.106*w*(p.y+0.75),p.y,p.z);
    let shaft = sd_cone_cap(q,vec3f(0,-0.75,0),vec3f(0,0.61,0),0.129,0.259);
    let shell = max(shaft,min(q.z-0.045,q.x+0.115));
    let grid = q.xz-0.059*clamp(round(q.xz/0.059),vec2f(-2.),vec2f(2.));
    let core = max(length(grid)-0.021,max(shaft+0.058,abs(q.y)-0.82));
    let root = sd_cap(q,vec3f(0,-0.49,0),vec3f(0,-1.,0),0.069);
    let plate = sd_box(p+vec3f(0,0.925,0.27),vec3f(0.64,0.147,0.268),0.072);
    var h = U2(vec2f(shell,33),vec2f(min(core,root),39));
    h = U2(h,vec2f(plate,36));
    return U2(h,vec2f(sd_cap(q,vec3f(0.119,0.812,0),vec3f(0.45,1.061,0),0.021),38));
}

fn transduction(p:vec3f,w:f32)->vec2f {
    let open = smoothstep(-0.3,0.53,w);
    let low = sd_ell(p-vec3f(-0.673,-0.818,0),vec3f(0.668,0.575,0.593));
    let high = sd_cap(p,vec3f(1.19+0.066*w,-0.55,0),vec3f(1.19+0.066*w,0.653,0),0.56);
    let section = max(min(low,high),max(p.z-0.16,length(p)-1.114));
    var h = vec2f(section,33);
    let q = p-vec3f(-0.481,-0.27,0.083);
    let gate = sd_ell(vec3f(abs(q.x)-0.081-0.053*open,q.y,q.z),vec3f(0.082,0.13,0.124));
    let pore = max(abs(q.x)-0.063,max(-q.z-0.095,-q.y-0.42));
    h.x = max(h.x,-pore);
    h = U2(h,vec2f(gate,40));
    let a = vec3f(-0.388,-0.194,0.082);
    let b = vec3f(0.666+0.066*w,0.573,0.082);
    let s = dot(p-a,b-a)/dot(b-a,b-a);
    let v = vec3f(p.xy,abs(p.z-0.082)-0.037);
    let strand = sd_cap(v,vec3f(a.xy,0),vec3f(b.xy,0),0.029+0.006*cos(113.*s));
    h = U2(h,vec2f(strand*0.83,select(41.,42.,s>0.32)));
    // Three successive ions cross only during the positive half-cycle.
    let cycle = fract(T()*0.63661977);
    let travel = smoothstep(0.055,0.445,cycle);
    let y = q.y+0.85*travel;
    let ion = length(vec3f(q.x,y-0.19*clamp(round(y/0.19),1.,3.),q.z))-0.035;
    return U2(h,vec2f(ion,43));
}

fn handshake(p:vec3f,w:f32)->vec2f {
    let v = rot(-0.53)*p.xy;
    let x = v.x-0.025*w;
    let y = v.y-0.06*sin(4.*v.x+w*0.29);
    var h = vec2f(2.,42);
    for(var i=cz();i<2;i++){
        let k = 1.-2.*f32(i);
        let j = clamp(round((k*x+0.234)/0.465),0.,2.);
        let t = k*x+0.234-j*0.465;
        let local = rot(k*0.23)*vec2f(t,k*y-0.137);
        let q = vec3f(local,p.z-0.038*sin(j*3.+k));
        let domain = sd_ell(q,vec3f(0.255,0.14,0.146));
        let hook = sd_cone_cap(q,vec3f(-0.141,-0.046,0),vec3f(-0.258,-0.189,0),0.104,0.061);
        let d = select(domain,smin(domain,hook,0.04),j==0.);
        h = U2(h,vec2f(d,select(42.,41.,i==1)));
        let ca = length(vec3f(abs(k*x-0.231)-0.2325,k*y-0.16,p.z-0.088))-0.044;
        h = U2(h,vec2f(ca,44));
    }
    return h*vec2f(0.73,1);
}

fn sdf(p:vec3f,scene:i32)->vec2f {
    let bound = length(p)-1.42;
    if bound>0.04 { return vec2f(bound,1); }
    let w = sin(4.*T());
    switch scene {
        case 0: { return ear(p); }
        case 1: { return meatus(p,w); }
        case 2,3: { return drum(p,w,scene==3); }
        case 4,5: { return bones(p,w,scene); }
        case 6,7: { return stirrup(p,w,scene==7); }
        case 8: { return snail(p); }
        case 9: { return duct(p,w); }
        case 10: { return waveSheet(p); }
        case 11: { return corti(p,w); }
        case 12: { return receptor(p,w); }
        case 13: { return bundle(p,w); }
        case 14: { return processCut(p,w); }
        case 15: { return transduction(p,w); }
        default: { return handshake(p,w); }
    }
}

fn tint(scene:i32)->vec3f {
    return select(vec3f(0.059,0.023,0.029),vec3f(0.013,0.044,0.063),scene>=8);
}
fn paint(id:i32,p:vec3f,n:vec3f,scene:i32)->Mat {
    let grain = fbm(p*11.);
    let ivory = vec3f(0.85,0.649,0.412)*(0.65+0.57*grain);
    let teal = vec3f(0.083,0.53,0.525);
    let gold = vec3f(1.,0.49,0.083);
    let rose = vec3f(0.777,0.228,0.17);
    switch id {
        case 1,2,3,4: {
            let c = select(vec3f(0.59,0.204,0.122),vec3f(0.771,0.334,0.206),id==2 || id==3);
            return matb(c*(0.68+0.56*grain),0.38,0.63,0.21,23.);
        }
        case 6: {
            let a = atan2(p.y+0.115,select(p.x+0.01,0.00001,abs(p.x+0.01)<0.00001));
            let stria = 0.059*cos(63.*a+grain)+0.04*sin(96.*length(p.xy));
            return matb(vec3f(0.41,0.49,0.526)*(0.73+0.42*grain+stria),0.77,0.49,0.081,18.);
        }
        case 7,43,44: { return Mat(vec3f(0.25,0.94,1.),0.56,0.18,0.77,0.,1.); }
        case 8,18,28,30,36: { return matb(rose*0.74,0.47,0.42,0.22,22.); }
        case 9,10,15,17,21,27,35,38,41: { return mat(gold,0.57,0.41); }
        case 12,14,16: { return matb(ivory*vec3f(1.,0.87,0.72),0.49,0.23,0.22,26.); }
        case 20: {
            let phase = (0.87-length(p.xy))*20.944-4.*T();
            return Mat(teal,0.72,0.39,0.23+0.21*cos(phase),0.08,9.);
        }
        case 22,24: { return matb(select(vec3f(0.062,0.232,0.43),vec3f(0.079,0.432,0.57),id==22),0.81,0.48,0.04,8.); }
        case 23,29,33,42: { return matb(teal*(0.79+0.45*grain),0.68,0.4,0.13,17.); }
        case 25: { return matb(rose*(0.94+0.092*cos(131.*p.x)),0.56,0.45,0.12,18.); }
        case 26,32,37: { return mat(vec3f(0.41,0.79,0.68),0.63,0.46); }
        case 31,39: { return mat(rose*vec3f(1.,1.51,0.91),0.56,0.47); }
        case 34,40: { return mat(vec3f(0.446,0.159,0.452),0.66,0.39); }
        default: { return matb(ivory,0.43,0.28,0.24,28.); }
    }
}
