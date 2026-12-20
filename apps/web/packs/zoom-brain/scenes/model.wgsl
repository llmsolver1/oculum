// Lateral hemisphere, anterior at left. Two warped families of sulci.
fn hemisphere(p:vec3f)->vec2f {
    let c = p.x + 0.28*p.y + 0.055*sin(11.*p.y+2.*p.z);
    let a = sin(14.*c + 1.1*sin(6.*p.z+4.*p.y));
    let b = cos(15.*p.y+1.7*sin(6.*p.x+3.*p.z)+0.4*sin(12.*p.z));
    let folds = mix(b,a,smoothstep(-0.4,0.,c));
    let groove = min(abs(folds), min(abs(c-0.18)*7.,abs(p.y+0.21-0.18*p.x)*8.+max(0.,-p.x-0.3)*6.));
    let body = sd_ell(p-vec3f(0.,0.09,0.),vec3f(1.09,0.73,0.61));
    let temporal = sd_ell(p-vec3f(0.17,-0.36,0.08),vec3f(0.67,0.32,0.5));
    let lobe = c<0.18 && p.y> -0.21+0.18*p.x;
    let d = smin(body,temporal,0.12)+0.095*exp(-5.*groove)+0.013*sin(23.*p.z+9.*p.x);
    return vec2f(0.52*d,select(1.,2.,lobe));
}

fn corona(p:vec3f)->vec2f {
    var h = vec2f(sd_cone_cap(p,vec3f(0.,-0.96,0.),vec3f(0.,-0.28,0.),0.12,0.19),3.);
    for(var i=cz();i<11;i++){
        let u = f32(i-5)*0.2;
        let start = vec3f(0.13*u,-0.36,0.);
        let bend = vec3f(u*0.37,0.17-0.16*u*u,0.13*sin(6.*u));
        let end = vec3f(u*0.94,0.86-0.53*u*u,bend.z*1.6);
        let fiber = smin(sd_cap(p,start,bend,0.052),sd_cone_cap(p,bend,end,0.052,0.079),0.025);
        h = U2(h,vec2f(fiber,4.));
        h = U2(h,vec2f(sd_ell(p-end,vec3f(0.14,0.12,0.19)),2.));
    }
    return h;
}

fn relay(p:vec3f)->vec2f {
    let q = p-vec3f(-0.44,-0.47,0.);
    var h = vec2f(sd_ell(q,vec3f(0.49,0.32,0.38)),5.);
    h = U2(h,vec2f(sd_ell(q-vec3f(0.17,0.06,0.24),vec3f(0.22,0.19,0.18)),6.));
    for(var i=cz();i<7;i++){
        let u = f32(i-3)*0.3;
        let k = vec3f(0.22+u*0.12,-0.14,0.18+0.09*u);
        let tip = vec3f(0.37+0.58*u,0.8-0.38*u*u,-0.12*u);
        let d = smin(sd_cap(p,vec3f(-0.18,-0.39,0.26),k,0.04),sd_cone_cap(p,k,tip,0.04,0.025),0.075);
        h = U2(h,vec2f(d,4.));
        h = U2(h,vec2f(sd_ell(p-tip,vec3f(0.15,0.14,0.22)),2.));
    }
    return h;
}

// Axial slice through one hemisphere. Medial at left, anterior up.
fn capsule_section(p:vec3f)->vec2f {
    let knee = vec3f(-0.22,0.14,0.);
    let a = sd_cap(p,knee,vec3f(0.16,0.86,0.),0.108);
    let b = sd_cap(p,knee,vec3f(0.24,-0.87,0.),0.121);
    var h = vec2f(min(a,b),select(3.,4.,a<b));
    h = U2(h,vec2f(sd_ell(p-vec3f(-0.4,-0.39,0.),vec3f(0.32,0.48,0.31)),5.));
    h = U2(h,vec2f(sd_ell(p-vec3f(-0.36,0.56,0.),vec3f(0.265,0.35,0.3)),7.));
    let l = p-vec3f(0.35,0.07,0.);
    h = U2(h,vec2f(sd_ell(l,vec3f(0.39,0.63,0.35))+0.19*abs(l.y),8.));
    h.x=max(h.x,p.z-0.073);
    return h;
}

fn ridge(p:vec3f)->vec2f {
    let x = p.x + 0.086*sin(4.6*p.y+2.*p.z)+0.12*p.y;
    let j = clamp(round(x/0.61),-1.,1.);
    let q = vec3f(x-j*0.61,p.y,p.z+0.12*abs(j));
    let d = smin(sd_box(q,vec3f(0.293,0.94,0.48),0.26),
                 sd_box(p+vec3f(0.,0.,0.33),vec3f(0.89,0.91,0.22),0.13),0.09);
    let cut = p.y+0.15*p.z-0.54;
    let id = select(select(1.,2.,j==0.),3.,d< -0.126);
    return vec2f(0.72*max(d,cut),id);
}

fn laminae(p:vec3f)->vec2f {
    let q = vec3f(p.x,p.y+0.09*p.x*p.x-0.04*sin(4.*p.z),p.z);
    let slab = sd_box(q,vec3f(0.83,0.88,0.36),0.052);
    var id = select(3.,1.,q.y> -0.65);
    if(q.y> -0.44 && q.y< -0.015){id=9.;}
    if(q.y>0.71){id=10.;}
    let x = q.x-0.31*clamp(round(q.x/0.31),-2.,2.);
    let v = vec3f(x,q.y,q.z-0.375);
    let node = sd_cone_cap(v,vec3f(0.,-0.3,0.),vec3f(0.,-0.11,0.),0.098,0.027);
    let trunk = sd_cone_cap(v,vec3f(0.,-0.72,0.),vec3f(0.,0.68,0.),0.016,0.013);
    let tuft = sd_cap(vec3f(abs(x),v.yz),vec3f(0.,0.64,0.),vec3f(0.113,0.784,0.03),0.012);
    let cell = smin(node,min(tuft,trunk),0.035);
    return vec2f(0.8*min(slab,cell),select(id,11.,cell<slab));
}

fn pyramidal(p:vec3f)->vec2f {
    let soma=sd_cone_cap(p,vec3f(0.,-0.22,0.),vec3f(0.,0.24,0.),0.243,0.064);
    var h=vec2f(max(soma,p.z-0.085),11.);
    h=U2(h,vec2f(sd_sphere(p+vec3f(0.,0.171,0.),0.145),12.));
    let axon=sd_cone_cap(p,vec3f(0.,-0.39,0.),vec3f(0.088,-1.03,-0.04),0.051,0.018);
    h=U2(h,vec2f(axon,4.));
    var tree=sd_cone_cap(p,vec3f(0.,0.16,0.),vec3f(-0.052,0.95,0.),0.061,0.012);
    for(var i=cz();i<6;i++){
        let u=f32(i);
        let v=vec3f(cos(1.047*u),0.,sin(1.047*u));
        let a=vec3f(0.,-0.227,0.);
        let k=a+v*0.48+vec3f(0.,0.11*sin(4.*u),0.);
        tree=min(tree,sd_cone_cap(p,a,k,0.068,0.032));
        let b=vec3f(-0.03,0.26+0.084*u,0.);
        tree=min(tree,sd_cone_cap(p,b,b+0.4*v+vec3f(0.,0.27,0.),0.03,0.011));
        for(var j=cz();j<2;j++){
            let tip=k+0.41*v+vec3f(0.085*v.z,f32(j)*0.38-0.27,-0.085*v.x);
            tree=min(tree,sd_cone_cap(p,k,tip,0.033,0.011));
        }
    }
    return U2(h,vec2f(tree,13.));
}

fn nuclear_cut(p:vec3f)->vec2f {
    let r=length(p);
    let cut=p.z-0.24-0.55*p.x;
    var h=vec2f(max(r-0.91,cut),select(14.,12.,r>0.826));
    let center=vec3f(-0.175,0.06,0.1);
    h=U2(h,vec2f(length(p-center)-0.292+0.009*sin(18.*p.x+T())*sin(20.*p.y),15.));
    // Pore complexes along a latitude of the intact envelope.
    let angle=atan2(p.y,p.x+0.000001);
    let u=round(angle*2.54648)*0.392699;
    let q=vec3f(rot(-u)*p.xy,p.z)-vec3f(0.892,0.,0.168);
    let pore=sd_torus(q.yxz,0.058,0.021);
    return U2(h,vec2f(max(pore,cut),4.));
}

fn nissl(p:vec3f)->vec2f {
    let y=p.y+0.092*sin(4.*p.x+2.*p.z)+0.06*p.z;
    let j=clamp(round(y/0.31),-2.,2.);
    let q=vec3f(p.x,y-j*0.31,p.z);
    let edge=length(q.xz*vec2f(0.85,1.))-0.714+0.029*j;
    let d=length(vec2f(max(edge,0.),q.y));
    let cut=p.z-0.435;
    var h=vec2f(max(d-0.073,cut),select(16.,17.,d<0.043));
    let tile=round(q.xz/0.146);
    let offset=(hash2(tile+j)-0.5)*0.045;
    let bead=length(vec3f(q.xz-tile*0.146-offset,abs(q.y)-0.097))-0.042;
    h=U2(h,vec2f(max(max(bead,edge+0.035),cut),18.));
    h.x*=0.69;
    return h;
}

fn residue(p:vec3f)->vec2f {
    let q=p+vec3f(0.07*sin(5.*p.y),0.05*cos(6.*p.z),0.);
    let d=sd_ell(q,vec3f(0.86,0.73,0.71));
    let cut=p.z-0.13+0.2*p.y;
    var h=vec2f(max(d,cut),select(19.,16.,d> -0.062));
    for(var i=cz();i<10;i++){
        let f=f32(i);
        let c=vec3f(cos(2.4*f),sin(2.4*f),0.)*sqrt(f)*0.19;
        let bead=length(q-c-vec3f(0.,0.,0.058))-0.111-0.052*hash1(f);
        h=U2(h,vec2f(max(bead,cut-0.06),select(20.,21.,i%3==0)));
    }
    h.x*=0.74;
    return h;
}

fn sdf(p:vec3f,scene:i32)->vec2f {
    switch scene {
        case 0:{return hemisphere(p);}
        case 1:{return corona(p);}
        case 2:{return relay(p);}
        case 3:{return capsule_section(p);}
        case 4:{return ridge(p);}
        case 5:{return laminae(p);}
        case 6:{return pyramidal(p);}
        case 7:{return nuclear_cut(p);}
        case 8:{return nissl(p);}
        default:{return residue(p);}
    }
}

fn paint(id:i32,p:vec3f,n:vec3f,scene:i32)->Mat {
    let mottling=fbm(p*14.);
    let grain=0.76+0.48*mottling;
    let wave=sin(7.*p.y+select(3.,-3.,scene==2)*T());
    if(id==3 || id==4){
        let fibers=fbm(vec3f(65.,3.,41.)*p);
        let c=select(vec3f(0.91,0.7,0.45),vec3f(0.28,0.76,0.77),id==4);
        return Mat(c*(0.62+0.68*fibers),0.38,0.38,select(0.,0.42*smoothstep(0.6,1.,wave),scene<4 || scene==6),0.19,24.);
    }
    if(id<=2){
        let c=select(vec3f(0.64,0.32,0.28),vec3f(0.98,0.47,0.25),id==2);
        let speck=select(1.,0.63+0.45*noise3(p*vec3f(55.,96.,55.)),scene==5);
        return matb(c*grain*speck,0.49,0.54,0.27,18.);
    }
    if(id==5 || id==9){return mat(vec3f(0.47,0.18,0.24)*grain,0.36,0.4);}
    if(id==6 || id==11 || id==20){return matb(vec3f(0.94,0.42,0.085)*grain,0.51,0.42,0.29,27.);}
    if(id==7){return mat(vec3f(0.49,0.38,0.69)*grain,0.47,0.46);}
    if(id==8 || id==10){return mat(vec3f(0.91,0.54,0.45)*grain,0.41,0.49);}
    if(id==12 || id==15 || id==18){return matb(vec3f(0.15,0.108,0.33)*grain,0.45,0.31,0.46,31.);}
    if(id==13 || id==21){return mat(vec3f(1.,0.684,0.23)*grain,0.57,0.44);}
    if(id==16){return mat(vec3f(0.26,0.55,0.65)*grain,0.46,0.34);}
    if(id==17){return mat(vec3f(0.056,0.134,0.23),0.24,0.13);}
    if(id==19){return matb(vec3f(0.37,0.113,0.026)*grain,0.26,0.21,0.6,32.);}
    return matb(vec3f(0.46,0.33,0.55)*(0.3+1.2*mottling),0.21,0.35,0.42,29.);
}
fn tint(scene:i32)->vec3f {
    return select(vec3f(0.086,0.037,0.048),vec3f(0.022,0.054,0.096),scene>=6);
}
