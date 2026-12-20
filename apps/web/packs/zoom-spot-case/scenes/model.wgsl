// Paired teaching models. Distances are illustrative; all annotations use
// the same surface ids as the highlighted tissue in the navigation list.
fn point_in_field()->vec2f {
    return vec2f(select(-0.27,0.27,U(34u)>=0.),select(-0.23,0.23,U(35u)>=0.));
}
fn field_chart(p:vec3f)->vec2f {
    let id=select(2.,1.,p.x>=0.)+select(2.,0.,p.y<0.);
    return vec2f(sd_box(p,vec3f(1.,0.93,0.046),0.032),id);
}
fn vessel(p:vec3f,scene:i32)->vec2f {
    let contract=scene==3 || scene==5;
    let phase=0.5+0.5*sin(T()*1.6);
    let pressure=select(0.,phase,contract)*exp(-6.*p.x*p.x);
    let q=p-vec3f(0.,0.19+0.09*sin(2.4*p.x),0.);
    let lumen=0.214-0.134*pressure;
    let wall=max(max(abs(length(q.yz)-lumen-0.039)-0.039,abs(p.x)-1.04),min(q.z-0.02,0.91-abs(p.x)));
    var h=vec2f(wall,12.);
    let obstruction=scene==4 || scene==21;
    let u=q.x-T()*0.32;
    let cell=vec3f(u-round(u/0.254)*0.254,q.yz);
    if(abs(p.x)<0.99 && (!obstruction || p.x< -0.21)){
        h=U2(h,vec2f(sd_ell(cell,vec3f(0.081,0.054,0.028)),13.));
    }
    if(obstruction){
        let l=q-vec3f(0.03,0.,0.);
        h=U2(h,vec2f(sd_ell(l,vec3f(0.235,0.213,0.16))+0.023*sin(34.*l.y)*cos(28.*l.x),14.));
    }
    if(scene==6 || scene==7) {
        let t=q-vec3f(-0.18,0.09+0.035*phase,0.139);
        h=U2(h,vec2f(length(t)-0.182+0.011*cos(t.x*48.)*sin(t.z*43.),15.));
    }
    for (var i=cz();i<3;i++){
        let y= -0.582+0.111*sin(p.x*6.+f32(i)*2.1);
        let plexus=max(length(vec2f(p.y-y,p.z+0.04*f32(i)))-0.038,abs(p.x)-0.95);
        let id=select(12.,11.,scene==3);
        h=U2(h,vec2f(plexus,select(id,23.,scene==5 && abs(p.x)<0.24)));
    }
    if(scene==7 || scene==19){
        for(var i=cz();i<6;i++){
            let k=f32(i);
            let drop=vec3f(0.21+0.12*cos(k*8.),-0.07-0.39*fract(T()*0.5+k*0.16666),0.1);
            h=U2(h,vec2f(length(p-drop)-0.029,16.));
        }
    }
    return h;
}
fn layers(p:vec3f,scene:i32)->vec2f {
    let j=clamp(round(p.x*5.),-5.,5.);
    let x=p.x-j*0.2;
    let loss=(scene==8 || scene==13 || scene==18) && abs(j)<1.5;
    let bottom=select(-0.66,-0.39,loss);
    let z=p.z+0.045*cos(3.*j);
    let soma=sd_ell(vec3f(x,p.y+0.14,z),vec3f(0.081,0.164,0.077));
    let receptor=sd_cone_cap(vec3f(x,p.y,z),vec3f(0.,-0.27,0.),vec3f(0.,bottom,0.),0.076,0.038);
    var h=vec2f(min(soma,receptor),select(9.,23.,loss));
    let pad=select(0.095,0.049,scene==14 && abs(j)<2.);
    h=U2(h,vec2f(sd_box(vec3f(x,p.y+0.735,p.z),vec3f(pad,0.062,0.24),0.018),10.));
    h=U2(h,vec2f(max(length(vec2f(p.y+0.88+0.04*cos(p.x*9.),p.z))-0.07,abs(p.x)-1.06),11.));
    if(scene==8) {
        h=U2(h,vec2f(length(p-vec3f(0.014,-0.52,0.077))-0.126,15.));
    }
    if(scene==14) {
        h=U2(h,vec2f(length(vec3f(x,p.y+0.637,p.z-0.132))-0.039,23.));
    }
    if(scene==19) {
        let v=vessel((p-vec3f(0.,0.41,0.))*1.18,scene);
        return U2(h,vec2f(v.x/1.18,v.y));
    }
    let m=clamp(round(p.x/0.304),-3.,3.);
    let q=p-vec3f(0.304*m,0.,-0.08);
    h=U2(h,vec2f(sd_ell(q-vec3f(0.,0.27,0.),vec3f(0.098,0.145,0.09)),8.));
    h=U2(h,vec2f(sd_cap(q,vec3f(0.,0.01,0.),vec3f(0.,0.62,0.),0.023),8.));
    h=U2(h,vec2f(sd_ell(q-vec3f(0.,0.65,0.),vec3f(0.149,0.121,0.146)),7.));
    h=U2(h,vec2f(sd_cap(q,vec3f(0.,0.01,0.),vec3f(0.12,-0.098,0.08),0.017),8.));
    if(scene==2 || scene==23) {
        let a=p-vec3f(0.,0.37,0.22);
        if(length(a)<0.41) {
            let v=vessel(a/0.244,3);
            h=U2(h,vec2f(v.x*0.244,v.y));
        }else{h.x=min(h.x,length(a)-0.34);}
    }
    return h;
}
fn fundus(p:vec3f)->vec2f {
    let r=length(p.xy);
    let q=p-vec3f(-point_in_field(),0.10);
    let ring=length(q.xy);
    let id=select(7.,5.,length(p.xy+vec2f(0.72,0.01))<0.124);
    var h=vec2f(max(max(r-1.05,abs(p.z+0.044)-0.047),0.25-ring),id);
    h=U2(h,vec2f(length(vec2f(ring-0.253,p.z-0.023))-0.019,6.));
    if(length(q)<0.39){
        let detail=layers(q/0.174,2);
        h=U2(h,vec2f(detail.x*0.174,detail.y));
    }else{h.x=min(h.x,length(q)-0.33);}
    return h;
}
fn organelle(p:vec3f,stressed:bool)->vec2f {
    let q=p-vec3f(0.,0.09*cos(3.*p.x),0.);
    let coat=sd_ell(q,vec3f(1.05,0.494,0.438));
    var h=vec2f(max(abs(coat)-0.042,q.z-0.033),20.);
    let i=clamp(round(q.x/0.19),-4.,4.);
    let s=select(1.,-1.,abs(i)%2.>0.5);
    let a=vec3f(q.x-i*0.19+0.029*sin(9.*q.y),q.y-0.122*s,q.z);
    let fold=max(sd_ell(a,vec3f(0.052,0.389,0.185)),coat+0.01);
    let damage=abs(i-2.)<1.1;
    h=U2(h,vec2f(fold,select(21.,23.,damage)));
    let u=fract(T()*0.51+0.5*i);
    let carrier=length(a-vec3f(0.039,s*(u-0.5)*0.52,0.17))-0.035;
    if(!stressed || i<0.){h=U2(h,vec2f(carrier,22.));}
    return h;
}
fn fuel(p:vec3f)->vec2f {
    let q=p-vec3f(0.,0.08,0.19);
    var h=vec2f(max(abs(sd_ell(p,vec3f(0.389,0.838,0.34)))-0.032,min(p.z,0.56-abs(p.y))),9.);
    h=U2(h,vec2f(sd_box(p+vec3f(0.,0.947,0.),vec3f(0.757,0.077,0.39),0.044),10.));
    for(var i=cz();i<3;i++){
        let l=q-vec3f(0.,(f32(i)-1.)*0.345,0.);
        let v=organelle(l/0.28,false);
        h=U2(h,vec2f(v.x*0.28,v.y));
    }
    return h;
}
fn neural(p:vec3f,scene:i32)->vec2f {
    let i=clamp(round(p.x/0.293),-3.,3.);
    let q=p-vec3f(0.293*i,0.,0.);
    var h=vec2f(sd_ell(q+vec3f(0.,0.603,0.),vec3f(0.112,0.306,0.11)),9.);
    let relay=sd_ell(q+vec3f(0.,0.066,0.),vec3f(0.078,0.153,0.068));
    h=U2(h,vec2f(min(relay,sd_cap(q,vec3f(0.,-0.30,0.),vec3f(0.,0.341,0.),0.016)),24.));
    let id=select(7.,23.,scene!=15 && i==0.);
    h=U2(h,vec2f(sd_ell(q-vec3f(0.,0.45,0.),vec3f(0.129,0.133,0.105)),id));
    let y=0.82+i*0.035;
    h=U2(h,vec2f(sd_cap(q,vec3f(0.,0.54,0.),vec3f(0.,y,0.),0.019),25.));
    h=U2(h,vec2f(sd_cap(p,vec3f(0.293*i,y,0.),vec3f(1.04,y,0.),0.016),25.));
    if(scene==12 && i!=0.) {
        h=U2(h,vec2f(length(q-vec3f(0.,fract(T()*0.69+i*0.1)-0.53,0.089))-0.039,22.));
    }
    return h;
}
fn three_sites(p:vec3f)->vec2f {
    let q=p-vec3f(0.,0.47,0.);
    let hemi=vec3f(abs(q.x)-0.354,q.yz);
    var h=vec2f(sd_ell(hemi,vec3f(0.335,0.49,0.29))+0.019*cos(26.*p.y+sin(11.*p.x)*2.),19.);
    let eye=p+vec3f(0.58,0.55,0.);
    h=U2(h,vec2f(length(eye)-0.309,17.));
    h=U2(h,vec2f(sd_cap(p,vec3f(-0.36,-0.32,0.),vec3f(-0.18,0.12,0.),0.042),17.));
    let c=p-vec3f(0.52,-0.517,0.);
    let a=atan2(c.y,c.x);
    let r=0.25+0.021*a;
    let spiral=min(abs(length(c.xy)-r),abs(length(c.xy)-r+0.132));
    h=U2(h,vec2f(length(vec2f(spiral,c.z))-0.052,18.));
    return U2(h,vec2f(sd_cap(p,vec3f(0.30,-0.35,0.),vec3f(0.20,0.08,0.),0.039),18.));
}
fn scans(p:vec3f,choose:bool)->vec2f {
    let u=p.y-select(-0.49,0.49,p.y>0.);
    let v=u+0.053*cos(4.5*p.x);
    let x=p.x+point_in_field().x;
    let which=i32(U(6u));
    let outer=select(p.y<0.,which==27,choose);
    var id=28.;
    if(abs(x)<0.235 && (!choose || which!=28)){
        if(outer && abs(v+0.154)<0.065){id=27.;}
        if(!outer && abs(v-0.08)<0.06){id=26.;}
    }
    if(choose && p.y>0.){id=select(28.,6.,length(vec2f(p.x,u)-point_in_field())<0.062);}
    return vec2f(sd_box(vec3f(p.x,u,p.z),vec3f(1.03,0.421,0.044),0.028),id);
}
fn sdf(p:vec3f,scene:i32)->vec2f {
    switch scene {
        case 0:{return field_chart(p);}
        case 1:{return fundus(p);}
        case 2,8,13,14,18,19,23:{return layers(p,scene);}
        case 3,4,5,6,7,21:{return vessel(p,scene);}
        case 9:{return three_sites(p);}
        case 10:{return fuel(p);}
        case 11,17:{return organelle(p,scene==17);}
        case 12,15,16:{return neural(p,scene);}
        case 20:{return scans(p,false);}
        default:{return scans(p,true);}
    }
}
fn paint(id:i32,p:vec3f,n:vec3f,scene:i32)->Mat {
    let grain=0.71+0.5*fbm(44.*p);
    let gold=vec3f(1.,0.7,0.22);
    let jade=vec3f(0.207,0.684,0.605);
    if(scene==0 || (scene==22 && p.y>0.)){
        let q=p.xy-vec2f(0.,select(0.,0.49,scene==22));
        let g=abs(fract(q*7.+0.5)-0.5);
        let spot=length(q-point_in_field());
        var rgb=mix(vec3f(0.16,0.237,0.279),vec3f(0.857),1.-smoothstep(0.017,0.034,min(g.x,g.y)));
        if(spot<0.071){rgb=select(vec3f(0.08),gold,spot>0.057);}
        if(length(q)<0.026){rgb=gold;}
        return Mat(rgb,0.03,0.,0.34,0.,1.);
    }
    if(scene==20 || scene==22) {
        let v=p.y-select(-0.49,0.49,p.y>0.)+0.053*cos(4.5*p.x);
        var l=0.183+0.22*pow(abs(cos(27.*v)),4.)+0.18*noise3(177.*p);
        if(abs(v)>0.302){l=0.074;}
        if(id==26){l=0.97;}
        if(id==27){l=0.079;}
        if(abs(p.x+point_in_field().x)<0.008 && abs(v)>0.32){return mat(gold,0.1,0.);}
        return Mat(vec3f(l),0.,0.,0.4,0.,1.);
    }
    if(scene==1 && id==7 && length(p.xy+point_in_field())>0.25){
        let vessel_dist=abs(abs(p.y)-0.61*sin(1.62*(p.x+0.72)));
        let base=vec3f(0.724,0.291,0.122)*grain;
        return mat(base*select(1.,0.46,vessel_dist<0.018 || length(p.xy)<0.09),0.3,0.28);
    }
    if(id==5 || id==14){return matb(vec3f(0.925,0.731,0.478)*grain,0.33,0.34,0.21,29.);}
    if(id==6 || id==16 || id==22){return Mat(gold,0.32,0.28,0.54,0.,1.);}
    if(id==7 || id==19){return matb(vec3f(0.848,0.399,0.301)*grain,0.46,0.48,0.4,31.);}
    if(id==8 || id==18 || id==24){return mat(vec3f(0.794,0.51,0.255)*grain,0.38,0.38);}
    if(id==9){return matb(jade*grain,0.59,0.34,0.25,44.);}
    if(id==10){return mat(vec3f(0.39,0.211,0.179)*grain,0.32,0.33);}
    if(id==11 || id==12){return matb(vec3f(0.663,0.132,0.087)*grain,0.57,0.52,0.18,19.);}
    if(id==13){return mat(vec3f(0.978,0.135,0.079),0.74,0.29);}
    if(id==15){return matb(vec3f(0.561,0.401,0.831)*grain,0.51,0.34,0.61,21.);}
    if(id==17){
        let r=length(p.xy+vec2f(0.58,0.55));
        return mat(select(vec3f(0.94,0.835,0.669),select(jade,vec3f(0.036),r<0.068),r<0.154),0.67,0.39);
    }
    if(id==20 || id==21){return matb(select(vec3f(0.883,0.321,0.162),vec3f(0.979,0.587,0.264),id==21)*grain,0.47,0.4,0.19,41.);}
    if(id==23){return mat(vec3f(0.223,0.109,0.223)*grain,0.26,0.2);}
    return Mat(gold*grain,0.44,0.37,0.13+0.15*sin(8.*p.x-3.*T()),0.13,18.);
}
fn tint(scene:i32)->vec3f {
    return select(vec3f(0.069,0.029,0.029),vec3f(0.018,0.036,0.062),scene==0 || scene==9 || scene==20 || scene==22);
}
