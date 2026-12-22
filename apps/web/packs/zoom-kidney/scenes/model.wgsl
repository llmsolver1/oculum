// Renal cortex. The front plane cuts across tubules and follows a cortical artery.
fn cortex(p:vec3f)->vec2f {
    let q = p + vec3f(0.,0.09*p.x*p.x,0.);
    let bed = sd_box(q+vec3f(0.,0.,0.13),vec3f(0.91,0.76,0.32),0.09);
    var d = vec2f(bed,1.);
    let a = q.x+0.07*sin(5.*q.y);
    let trunk = length(vec2f(a,q.z-0.23))-0.046;
    let row = clamp(round(q.y/0.43),-1.,1.);
    let b = vec3f(abs(q.x),q.y-row*0.43,q.z-0.24);
    let c = vec3f(0.4+0.085*sin(row*2.+sign(q.x)),0.06*sign(q.x),0.);
    let twig = sd_cone_cap(b,vec3f(abs(q.x)-abs(a),-0.1,0.),c,0.028,0.016);
    d=U2(d,vec2f(max(abs(q.y)-0.75,smin(trunk,twig,0.03))-0.006*pulse(0.)+0.003,2.));
    let g=length(b-c);
    d=U2(d,vec2f(max(g-0.139,b.z-0.061),3.));
    d=U2(d,vec2f(g-0.112+0.009*sin(b.x*92.)*sin(b.y*83.),4.));
    let xy=q.xy+0.026*sin(23.*q.yx+q.z*6.);
    let r=length(xy-0.135*round(xy/0.135));
    let tub=max(abs(r-0.039)-0.016,abs(q.z-0.18)-0.068-0.015*sin(q.x*24.));
    d=U2(d,vec2f(max(max(tub,g*-1.+0.14),sd_box(q,vec3f(0.89,0.73,0.32),0.05))*0.61,5.));
    return d;
}

// Lobulated tuft, framed either by the opened capsule or by its vascular stalk.
fn tuft(p:vec3f,whole:bool)->vec2f {
    let s=select(1.0,0.78,whole);
    let q=p/s;
    let beat=0.010*pulse(0.)-0.005;
    var d=vec2f(sd_ell(q,vec3f(0.49,0.46,0.39)),6.);
    for(var i=cz();i<6;i++){
        let a=f32(i)*1.0472+0.24;
        let v=rot(a)*q.xy;
        let w=rot(0.53*sin(3.1*a)+0.32)*vec2f(v.y,q.z-0.05);
        let l=vec3f(v.x-0.39,w);
        // Two oblique returns per lobe, into a common mesangial core.
        let turn=length(vec2f(length(l.xz)-0.322,l.y+0.072*sin(9.*l.z)))-0.088;
        let arch=length(vec2f(length(l.xy-vec2f(0.12,0.))-0.205,l.z-0.14))-0.073;
        d=U2(d,vec2f((smin(turn,arch,0.044)-beat)*0.71,4.));
    }
    let incoming=sd_cone_cap(p,vec3f(-1.04,0.32,0.),vec3f(-0.2,0.01,0.04),0.128,0.082);
    let outgoing=sd_cap(p,vec3f(-1.02,-0.18,0.1),vec3f(-0.23,-0.09,0.),0.083);
    d.x*=s;
    d=U2(d,vec2f(incoming-beat,2.));
    d=U2(d,vec2f(outgoing,7.));
    if whole {
        let shell=abs(length(p)-0.795)-0.042;
        let rim=max(max(shell,p.z-0.19-0.15*p.y),0.147-length(p.yz));
        d=U2(d,vec2f(rim,3.));
        let neck=vec3f(p.x-0.956,p.y+0.18*(p.x-0.77),p.z);
        d=U2(d,vec2f(max(abs(length(neck.yz)-0.168)-0.058,abs(neck.x)-0.203),5.));
    }else{
        let hub=sd_ell(q-vec3f(0.23,0.14,0.45),vec3f(0.19,0.145,0.108));
        var cell=hub;
        for(var i=cz();i<5;i++){
            let a=f32(i)*1.256;
            let r=vec3f(rot(a)*(q.xy-vec2f(0.23,0.14)),q.z);
            cell=smin(cell,sd_cone_cap(r,vec3f(0.,0.,0.46),vec3f(0.34,0.04,0.31),0.065,0.026),0.05);
        }
        d=U2(d,vec2f(cell,8.));
    }
    return d;
}

fn capillary(p:vec3f)->vec2f {
    let q=p-vec3f(0.,0.14-0.26*p.x*p.x,0.);
    let cut=max(abs(q.x)-0.99,min(q.z-0.05,0.28-abs(q.y)));
    let r=length(q.yz);
    var d=vec2f(max(abs(r-0.405)-0.034,cut),9.);
    d=U2(d,vec2f(max(abs(r-0.461)-0.024,cut),10.));
    let x=q.x-0.79*round(q.x/0.79-T()*0.43)-0.79*T()*0.43;
    let disk=vec3f(rot(0.46)*vec2f(x,q.y),q.z);
    d=U2(d,vec2f(max(sd_rbc(disk.yxz,0.339),abs(q.x)-1.0),11.));
    let ridge=q.x+0.042*sin(8.*q.z+q.y*3.);
    let foot=length(vec2f(ridge-0.118*round(ridge/0.118),r-0.516))-0.049;
    let body=sd_ell(q-vec3f(-0.2,0.61,0.),vec3f(0.37,0.19,0.32));
    let arm=sd_cap(q,vec3f(-0.84,0.54,0.07),vec3f(0.87,0.54,0.07),0.066);
    d=U2(d,vec2f(smin(body,arm,0.07),8.));
    d=U2(d,vec2f(max(foot,cut),12.));
    d.x*=0.75;
    return d;
}

fn pores(xz:vec2f,pitch:f32)->f32 {
    let a=xz/pitch;
    let b=a-0.5;
    return pitch*min(length(a-round(a)),length(b-round(b)));
}

// A stepped section leaves successive interfaces visible from above.
fn wall(p:vec3f)->vec2f {
    let q=p+vec3f(0.,0.065*sin(p.x*3.+p.z+0.12*sin(4.2*T())),0.);
    let sheet=sd_box(q-vec3f(0.,-0.34,0.05),vec3f(0.94,0.079,0.68),0.035);
    var d=vec2f(max(sheet,0.042-pores(q.xz,0.196)),9.);
    d=U2(d,vec2f(sd_box(q-vec3f(0.,-0.107,-0.09),vec3f(0.94,0.157,0.54),0.035),10.));
    let u=q.x+0.032*sin(q.z*6.);
    let j=clamp(round(u/0.193),-4.,4.);
    let side=cos(j*3.141593);
    let w=vec3f(u-j*0.193,q.y-0.169,q.z+0.2-0.075*side);
    let foot=sd_box(w,vec3f(0.081,0.122,0.357),0.067);
    d=U2(d,vec2f(foot,select(12.,13.,side>0.)));
    let bridge=sd_box(q-vec3f(0.,0.113,-0.2),vec3f(0.8,0.013,0.26),0.012);
    d=U2(d,vec2f(bridge,14.));
    d.x*=0.8;
    return d;
}

fn lining(p:vec3f)->vec2f {
    let q=p+vec3f(0.,0.115*sin(p.x*2.+p.z+0.1*sin(4.2*T())),0.);
    let sheet=sd_box(q,vec3f(0.98,0.078,0.71),0.065);
    let h=pores(q.xz+0.022*sin(q.zx*8.),0.296);
    let hole=min(0.077-h, length(q.xz+vec2f(0.52,0.19))-0.37);
    let ridge=sd_ell(q-vec3f(-0.52,0.03,-0.19),vec3f(0.4,0.19,0.33));
    var d=vec2f(smax(smin(sheet,ridge,0.06),hole,0.035)*0.76,9.);
    d=U2(d,vec2f(sd_ell(q-vec3f(-0.52,0.135,-0.19),vec3f(0.289,0.122,0.23))*0.8,15.));
    return U2(d,vec2f(sd_box(q+vec3f(0.,0.18,0.),vec3f(0.965,0.1,0.69),0.05)*0.8,10.));
}

fn coat(p:vec3f)->vec2f {
    let r=length(p.xz);
    var d=vec2f(smax(sd_box(p+vec3f(0.,0.32,0.),vec3f(0.94,0.16,0.67),0.07),0.305-r,0.1),9.);
    let a=p.xz-vec2f(0.055*sin(T()*1.6+p.z*3.)+0.105,0.04)*(p.y+0.16);
    let j=clamp(round(a/0.147),vec2f(-6.,-4.),vec2f(6.,4.));
    let h=0.23+0.32*hash2(j+7.);
    let q=vec3f(a-j*0.147,p.y);
    let stem=sd_cap(q,vec3f(0.,0.,-0.175),vec3f(0.,0.,h),0.019);
    let twig=sd_cap(vec3f(abs(q.x),q.yz),vec3f(0.,0.,h-0.22),vec3f(0.057,0.,h-0.08),0.013);
    d=U2(d,vec2f(max(0.32-length(a),min(stem,twig))*0.77,16.));
    return U2(d,vec2f(max(0.32-length(a),length(q-vec3f(0.,0.,h))-0.035)*0.77,17.));
}

fn fenestra(p:vec3f)->vec2f {
    let r=length(p.xz);
    let aperture=0.41+0.024*cos(5.*p.x+3.*p.z);
    let slab=sd_cyl_y(p,0.25,0.976);
    let rim=smax(smax(slab,aperture-r,0.18),min(p.z-0.09,0.259-abs(p.x)),0.04);
    var d=vec2f(rim*0.86,select(9.,18.,r<0.525 || abs(p.y)>0.21));
    let j=clamp(round((p.x+0.12)/0.24),0.,1.);
    let y=1.6*(fract(T()*0.38+j*0.31+0.5)-0.5);
    let bead=length(p-vec3f(j*0.24-0.12,y,0.05*sin(j*8.+y*4.)))-0.048;
    return U2(d,vec2f(max(bead,abs(p.x)-0.26),19.));
}

fn matrix_net(p:vec3f)->vec2f {
    let clip=sd_box(p,vec3f(0.93,0.46,0.682),0.11);
    var d=vec2f(3.,10.);
    for(var i=cz();i<3;i++){
        let f=f32(i);
        let a=rot(1.047*f+0.17)*p.xz;
        let u=a.x+0.05*sin(7.*a.y+f*3.+p.y);
        let v=p.y+0.06*cos(8.*a.y+f*3.)-0.074*f;
        let b=vec2f(u,v)-vec2f(0.292,0.38)*round(vec2f(u/0.292,v/0.38));
        let rope=length(b)-0.029-0.005*sin(63.*a.y);
        d=U2(d,vec2f(rope,select(10.,20.,i==2)));
        let node=length(vec3f(b,a.y-0.34*round(a.y/0.34)))-0.057;
        d=U2(d,vec2f(node,21.));
    }
    return vec2f(max(clip,d.x*0.66),d.y);
}

// Schematic laminin heterotrimer: three short arms and a shared coiled coil.
fn laminin(p:vec3f)->vec2f {
    let q=p-vec3f(0.,0.294,0.);
    var d=vec2f(2.,20.);
    for(var i=cz();i<3;i++){
        let f=f32(i);
        let a=rot((f-1.)*1.39)*q.xy;
        let w=vec3f(a,q.z-0.12*(f-1.)*a.y);
        let tip=0.56+0.065*f;
        let bead=clamp(round(w.y/0.102),0.,5.);
        let arm=sd_cap(w,vec3f(0.),vec3f(0.,tip,0.),0.045);
        let repeat=length(w-vec3f(0.,bead*0.102,0.))-0.063;
        d=U2(d,vec2f(min(arm,repeat)*0.88,22.+f));
        d=U2(d,vec2f(length(w-vec3f(0.,tip,0.))-0.115,25.));
        let angle=f*2.094+13.*q.y;
        let helix=vec3f(q.xz-0.045*vec2f(cos(angle),sin(angle)),q.y);
        d=U2(d,vec2f(sd_cap(helix,vec3f(0.),vec3f(0.,0.,-0.93),0.043)*0.72,22.+f));
    }
    let end=p+vec3f(0.,0.76,0.);
    let lobe=vec3f(abs(end.x),end.yz);
    let pair=length(lobe-vec3f(0.105,0.039,0.))-0.113;
    let lower=length(lobe-vec3f(0.079,-0.114,0.016))-0.097;
    return U2(d,vec2f(min(min(pair,lower),length(end-vec3f(0.,0.,0.102))-0.107),26.));
}

fn sdf(p:vec3f,scene:i32)->vec2f {
    let bound=length(p)-1.34;
    if bound>0.08 { return vec2f(bound,1.); }
    switch scene {
        case 0:{return cortex(p);}
        case 1,2:{return tuft(p,scene==1);}
        case 3:{return capillary(p);}
        case 4:{return wall(p);}
        case 5:{return lining(p);}
        case 6:{return coat(p);}
        case 7:{return fenestra(p);}
        case 8:{return matrix_net(p+vec3f(0.,0.014*sin(3.*p.x+T()*2.),0.));}
        default:{return laminin(p+vec3f(0.027*sin(1.6*T())*p.y*p.y,0.,0.));}
    }
}
fn paint(id:i32,p:vec3f,n:vec3f,scene:i32)->Mat {
    let stain=0.72+0.46*fbm(p*14.);
    switch id {
        case 1:{return matb(vec3f(0.5,0.118,0.081)*stain,0.24,0.5,0.38,23.);}
        case 2,4,7,11:{
            let red=select(vec3f(0.68,0.046,0.038),vec3f(0.39,0.034,0.072),id==7 || id==11);
            return matb(red*stain*(1.+0.09*sin(13.*p.x-T()*5.)),0.61,0.38,0.13,18.);
        }
        case 3,5:{return matb(vec3f(0.98,0.58,0.345)*stain,0.42,0.52,0.2,25.);}
        case 6,15,24:{return mat(vec3f(0.34,0.15,0.47)*stain,0.41,0.42);}
        case 8,12,22:{return matb(vec3f(0.18,0.56,0.57)*stain,0.48,0.43,0.18,16.);}
        case 13,16,20:{return mat(vec3f(0.31,0.77,0.62)*stain,0.37,0.44);}
        case 9,23:{return matb(vec3f(0.86,0.251,0.214)*stain,0.51,0.42,0.17,21.);}
        case 10:{return matb(vec3f(0.91,0.597,0.284)*stain,0.29,0.58,0.33,26.);}
        case 14,17,21,26:{return Mat(vec3f(1.,0.55,0.116),0.54,0.36,0.074,0.11,14.);}
        case 18:{return mat(vec3f(1.,0.508,0.362),0.52,0.45);}
        default:{return Mat(vec3f(0.46,0.84,1.),0.52,0.4,0.15,0.1,13.);}
    }
}
fn tint(scene:i32)->vec3f {
    return select(vec3f(0.079,0.022,0.038),vec3f(0.018,0.046,0.068),scene>=4);
}
