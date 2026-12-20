// Patient-view coordinates throughout. The fundus deliberately uses a
// different left/right convention from an examiner-facing photograph.
fn quadrant()->vec2f {
    return vec2f(select(-1.,1.,U(34u)>=0.),select(-1.,1.,U(35u)>=0.));
}
fn spot_position()->vec2f {return quadrant()*vec2f(0.26,0.22);}
fn field_id(q:vec2f)->f32 {
    return 1.+select(0.,1.,q.x<0.)+select(0.,2.,q.y<0.);
}

fn field_view(p:vec3f)->vec2f {
    let panel=sd_box(p,vec3f(1.015,0.949,0.045),0.039);
    return vec2f(panel,field_id(p.xy));
}

fn projection(p:vec3f)->vec2f {
    let r=length(p);
    let globe=max(max(r-0.925,0.84-r),max(p.z-0.02,-0.69-p.x));
    var h=vec2f(globe,8.);
    let cornea=abs(length(p+vec3f(0.41,0.,0.))-0.631)-0.02;
    h=U2(h,vec2f(max(cornea,max(p.z-0.021,p.x+0.69)),5.));
    let lens=sd_ell(p+vec3f(0.49,0.,0.),vec3f(0.158,0.359,0.359));
    h=U2(h,vec2f(max(lens,p.z-0.014),5.));
    let aperture=max(sd_cyl_x(p+vec3f(0.674,0.,0.),0.022,0.534),0.194-length(p.yz));
    h=U2(h,vec2f(max(aperture,p.z-0.02),16.));
    let sy=quadrant().y;
    let focus=vec3f(0.809,-sy*0.216,0.039);
    let x=clamp(p.x,-1.161,0.809);
    let axis=sy*(0.809-x)*0.229-sy*0.216;
    let gap=(0.064-0.025*sat((x+1.)/0.53))*sat((0.809-x)/1.279);
    let j=clamp(round((p.y-axis)/max(0.001,gap)),-2.,2.);
    let beam=length(vec3f(p.x-x,p.y-axis-j*gap,p.z-0.04))-0.0045;
    h=U2(h,vec2f(beam,6.));
    return U2(h,vec2f(length(p-focus)-0.047,7.));
}

fn circulation(p:vec3f)->vec2f {
    let phase=0.5+0.5*sin(T()*1.28);
    let q=vec3f(p.x,p.y-0.113-0.067*sin(3.*p.x),p.z);
    let narrowing=phase*exp(-7.2*q.x*q.x);
    let lumen=0.181-0.114*narrowing;
    let wall=max(abs(length(q.yz)-lumen-0.037)-0.037,abs(q.x)-1.025);
    var h=vec2f(max(wall,min(q.z-0.01,0.88-abs(q.x))),11.);
    // Illustrative transit, not a velocity calculation. Keep cell centres
    // within the lumen at its narrowest point.
    let x=q.x-(0.347*T()+0.137*cos(T()*1.28));
    let f=x-0.224*round(x/0.224);
    let cell=sd_rbc(vec3f(q.y,f,q.z),0.06);
    h=U2(h,vec2f(max(cell,abs(q.x)-1.018),12.));
    let u=p.y+0.486;
    let split=0.145*sin(5.3*p.x);
    let twig=length(vec2f(abs(u)-abs(split),p.z+0.034))-0.031;
    let link=sd_cap(p,vec3f(-0.747,-0.018,-0.04),vec3f(-0.821,-0.375,-0.034),0.035);
    h=U2(h,vec2f(min(link,max(abs(p.x)-0.98,twig)),14.));
    h.x*=0.64;
    return h;
}

// Retinal tile in its anatomical neighbourhood: ganglion cells above,
// inner nuclear layer, photoreceptors, pigment epithelium and choroid below.
fn patch_layers(p:vec3f,injury:i32)->vec2f {
    let q=vec3f(p.x,p.y+0.087*p.x*p.x-0.012*cos(7.*p.x+3.*p.z),p.z);
    let bounds=sd_box(q,vec3f(0.961,0.913,0.352),0.046);
    if(bounds>0.042){return vec2f(bounds*0.74,16.);}
    let bottom=sd_box(q+vec3f(0.,0.766,0.),vec3f(0.951,0.059,0.35),0.018);
    var h=vec2f(bottom,16.);
    let tile=clamp(round(q.xz/0.105),vec2f(-8.,-3.),vec2f(8.,3.));
    let v=vec3f(q.x-tile.x*0.105,q.y,q.z-tile.y*0.105);
    let seed=hash2(tile);
    let outer_loss=select(0.,1.-smoothstep(0.09,0.34,abs(q.x)),injury==1);
    let widespread=select(0.,smoothstep(0.035,0.535,abs(q.x)),injury==2);
    let loss=max(outer_loss,widespread);
    let end=-0.688+0.235*loss+0.015*seed;
    let segment=sd_cone_cap(v,vec3f(0.,end,0.),vec3f(0.,-0.36,0.),0.025,0.039);
    let nucleus=sd_ell(v+vec3f(0.,0.285+seed*0.042,0.),vec3f(0.041,0.092,0.044));
    let fibre=sd_cap(v,vec3f(0.,-0.256,0.),vec3f(0.,-0.148,0.),0.012);
    h=U2(h,vec2f(min(segment,min(nucleus,fibre)),select(13.,18.,loss>0.2)));
    let row=clamp(round(q.xz/0.186),vec2f(-4.,-1.),vec2f(4.,1.));
    let b=vec3f(q.x-row.x*0.186,q.y,q.z-row.y*0.186);
    let soma=sd_ell(b-vec3f(0.,0.108+0.059*hash2(row),0.),vec3f(0.066,0.097,0.071));
    let bipolar=sd_cap(b,vec3f(0.,-0.085,0.),vec3f(0.,0.402,0.),0.016);
    let arms=vec3f(abs(b.x),b.yz);
    let top=sd_cap(arms,vec3f(0.,0.38,0.),vec3f(0.081,0.472,0.),0.015);
    let tips=sd_cap(arms,vec3f(0.,-0.052,0.),vec3f(0.081,-0.143,0.),0.012);
    h=U2(h,vec2f(min(min(bipolar,soma),min(top,tips)),14.));
    let r=clamp(round(q.xz/0.282),vec2f(-3.,-1.),vec2f(3.,1.));
    let a=vec3f(q.x-r.x*0.282,q.y,q.z-r.y*0.282);
    let ganglion=sd_ell(a-vec3f(0.,0.645,0.),vec3f(0.102,0.093,0.088));
    let branches=sd_cone_cap(vec3f(abs(a.x),a.yz),vec3f(0.,0.618,0.),vec3f(0.124,0.464,0.),0.031,0.014);
    h=U2(h,vec2f(min(ganglion,branches),15.));
    let plexus=sd_cyl_x(vec3f(q.x,q.y+0.115-0.019*sin(q.x*14.+tile.y),v.z),0.938,0.024);
    h=U2(h,vec2f(plexus,11.));
    let choroid=sd_cyl_x(vec3f(q.x,q.y+0.855+0.012*sin(q.x*10.+tile.y),v.z),0.94,0.047);
    h=U2(h,vec2f(choroid,17.));
    let axon=sd_cyl_x(vec3f(q.x,q.y-0.79+0.014*sin(q.x*9.+tile.y),v.z),0.92,0.037);
    h=U2(h,vec2f(axon,19.));
    return vec2f(h.x*0.72,h.y);
}

fn posterior(p:vec3f,axons:bool)->vec2f {
    let q=p.xy;
    let z=p.z-0.061*dot(q,q);
    let base=sd_cyl_y(vec3f(q.x,z,q.y),0.045,1.015)*0.9;
    if(base>0.021){return vec2f(base,8.);}
    let d=q-vec2f(-0.639,0.044);
    let u=max(d.x,0.);
    let arc=0.525*(1.-exp(-5.3*u))-0.058*u*u;
    let v=abs(d.y+0.031*sin(d.x*7.));
    let thickness=1.-0.45*u;
    var id=select(8.,10.,length(q)<0.154);
    if(axons && d.x>0. && abs(v-arc)<0.091 && d.y*quadrant().y<0.){id=19.;}
    if(length(d*vec2f(1.09,0.91))<0.124){id=9.;}
    let main=abs(v-arc-0.022*sin(11.*u));
    let vein=abs(v-arc+0.072+0.033*sin(u*6.));
    let branch=abs(v-arc-0.83*abs(u-0.538)+0.02*sin(17.*u));
    if((d.x>0. && min(main,vein)<0.016*thickness) || (d.x<0. && abs(v+1.22*d.x)<0.009)
       || (d.x>0. && branch<0.005)){id=11.;}
    if(abs(length(q+spot_position())-0.174)<0.009){id=7.;}
    return vec2f(base,id);
}

// The coordinate changes agree with the authored child scales. One call
// site per expensive distance function keeps shader compilation bounded.
fn magnified(p:vec3f,scene:i32)->vec2f {
    var h=vec2f(5.,8.);
    var q=p;
    var size=1.;
    if(scene==2){
        h=posterior(p,false);
        size=0.157;
        q=(p-vec3f(-spot_position(),0.11))/size;
        let bound=sd_box(q,vec3f(1.05,1.,0.48),0.03)*size;
        if(bound>0.008){return vec2f(min(h.x,bound),h.y);}
    }
    if(scene==4){
        // Retain a dimmer continuation of the parent layers around the
        // magnified vascular window, using the identical tissue coordinates.
        let nearby=patch_layers(p*0.258+vec3f(0.,0.394,0.243),0);
        h=vec2f(max(nearby.x/0.258,p.z+0.19),nearby.y);
    }else{
        let injury=select(select(0,1,scene==6),2,scene==10);
        let slab=patch_layers(q,injury);
        h=U2(h,vec2f(slab.x*size,slab.y));
        if(injury!=0){return h;}
        size*=0.258;
        q=(q-vec3f(0.,0.394,0.243))/0.258;
        let bound=sd_box(q,vec3f(1.084,0.744,0.302),0.02)*size;
        if(bound>0.007){return vec2f(min(h.x,bound),h.y);}
    }
    let vessel=circulation(q);
    return U2(h,vec2f(vessel.x*size,vessel.y));
}

fn scan(p:vec3f,compare:bool)->vec2f {
    let upper=p.y>=0.;
    let u=p.y-select(-0.472,0.472,upper);
    let d=sd_box(vec3f(p.x,u,p.z),vec3f(1.,0.431,0.056),0.021);
    if(compare && upper) {
        let delta=vec2f(p.x,u)-spot_position();
        return vec2f(d,select(22.,7.,length(delta)<0.062));
    }
    let x=p.x+spot_position().x;
    let site=exp(-19.*x*x);
    let depth=u+0.038*cos(5.2*p.x);
    let select_id=i32(U(6u));
    let outer=compare && select_id==13;
    let normal=compare && select_id==24;
    var id=21.;
    if(site>0.3 && !normal) {
        if(outer && abs(depth+0.15)<0.055){id=13.;}
        if(!outer && abs(depth-0.065)<0.055){id=select(18.,23.,upper || compare);}
    }
    return vec2f(d,id);
}

fn circuit(p:vec3f)->vec2f {
    let col=clamp(round(p.x/0.272),-3.,3.);
    let q=p-vec3f(col*0.272,0.,0.);
    let id=select(20.,18.,col==0.);
    let receptor=sd_cone_cap(q,vec3f(0.,-0.864,0.),vec3f(0.,-0.416,0.),0.052,0.094);
    let stem=sd_cap(q,vec3f(0.,-0.38,0.),vec3f(0.,0.225,0.),0.022);
    let soma=sd_ell(q+vec3f(0.,0.101,0.),vec3f(0.081,0.135,0.089));
    var dendrite=3.;
    for(var i=cz();i<7;i++){
        dendrite=min(dendrite,sd_cone_cap(p,vec3f(0.,0.57,0.),vec3f((f32(i)-3.)*0.272,0.232,0.),0.052,0.021));
    }
    let output=sd_ell(p-vec3f(0.,0.63,0.),vec3f(0.161,0.158,0.131));
    let axon=sd_cap(p,vec3f(0.,0.739,0.),vec3f(0.99,0.893,0.),0.039);
    return U2(vec2f(min(receptor,min(stem,soma)),id),vec2f(min(min(output,dendrite),axon),15.));
}
fn paired_fields(p:vec3f)->vec2f {
    let v=vec3f(abs(p.x)-0.539,p.y-0.28,p.z);
    let d=sd_box(v,vec3f(0.491,0.495,0.034),0.049);
    let field=vec2f(p.x-select(-0.539,0.539,p.x>0.),v.y);
    var h=vec2f(d,select(22.,18.,length(field-spot_position()*0.81)<0.058));
    let destination=vec3f(-quadrant().x*0.272,-0.847,0.);
    let branch=sd_cap(p,vec3f(0.,-0.537,0.),destination,0.044);
    let source=sd_cap(vec3f(abs(p.x),p.yz),vec3f(0.531,-0.276,0.),vec3f(0.,-0.537,0.),0.035);
    return U2(h,vec2f(min(min(source,branch),length(p-destination)-0.105),19.));
}

fn sdf(p:vec3f,scene:i32)->vec2f {
    switch scene {
        case 0:{return field_view(p);}
        case 1:{return projection(p);}
        case 2,3,4,6,10:{return magnified(p,scene);}
        case 5,11:{return scan(p,scene==11);}
        case 7:{return circuit(p);}
        case 8:{return posterior(p,true);}
        default:{return paired_fields(p);}
    }
}

fn grid_ink(q:vec2f,spacing:f32)->vec3f {
    let a=abs(fract(q/spacing+0.5)-0.5)*spacing;
    let grid=1.-smoothstep(0.002,0.005,min(a.x,a.y));
    let base=mix(vec3f(0.079,0.104,0.128),vec3f(0.62,0.676,0.712),grid);
    return mix(base,vec3f(1.,0.718,0.26),1.-smoothstep(0.018,0.033,length(q)));
}

fn paint(id:i32,p:vec3f,n:vec3f,scene:i32)->Mat {
    let grain=0.74+0.51*fbm(36.*p);
    let gold=vec3f(1.,0.651,0.171);
    let mint=vec3f(0.173,0.735,0.617);
    let red=vec3f(0.668,0.085,0.057);
    if(scene==4 && p.z< -0.188 && id!=11 && id!=12){
        return matb(vec3f(0.361,0.177,0.116)*grain,0.25,0.45,0.12,18.);
    }
    if(scene==0) {
        let q=p.xy;
        let ghost=abs(q)-abs(spot_position());
        let outline=1.-smoothstep(0.004,0.011,abs(length(ghost)-0.084));
        let r=length(q-spot_position());
        let grey=mix(vec3f(0.008,0.009,0.014),grid_ink(q,0.13),smoothstep(0.048,0.074,r));
        let colour=mix(grey,select(vec3f(0.413,0.51,0.564),gold,r<0.135),outline);
        return Mat(colour,0.04,0.02,0.34,0.,1.);
    }
    if((scene==9 && id==22) || (scene==11 && p.y>0. && id!=7)) {
        let q=select(vec2f(p.x-select(-0.539,0.539,p.x>0.),p.y-0.28),vec2f(p.x,p.y-0.472),scene==11);
        return Mat(grid_ink(q,0.102),0.04,0.03,0.31,0.,1.);
    }
    if(scene==5 || (scene==11 && p.y<0.)){
        let y=p.y-select(-0.472,0.472,p.y>=0.)+0.038*cos(p.x*5.2);
        let x=p.x+spot_position().x;
        let dent=select(0.,0.073*exp(-24.*x*x),scene==5 && p.y<0.);
        let depth=y+dent*smoothstep(-0.1,0.18,y);
        var grey=select(0.04,0.27+0.087*cos(depth*60.)+0.068*sin(depth*34.),abs(depth)<0.284);
        grey+=0.48*exp(-3300.*(depth+0.236)*(depth+0.236));
        if(id==23){grey=0.94;}
        if(id==13 || id==18){grey=0.113;}
        let image=vec3f(grey)*(0.66+0.68*noise3(p*155.));
        let crosshair=(1.-smoothstep(0.003,0.008,abs(x)))*smoothstep(0.29,0.335,abs(y));
        return Mat(mix(image,gold,crosshair),0.025,0.01,0.24,0.,1.);
    }
    if(id==5){return mat(vec3f(0.574,0.831,0.909),0.81,0.49);}
    if(id==6 || id==7){return Mat(gold,0.33,0.31,0.49+0.2*cos(14.*p.x-T()*4.),0.,1.);}
    if(id==8){return matb(vec3f(0.661,0.226,0.083)*grain,0.44,0.51,0.26,32.);}
    if(id==9){return mat(vec3f(0.984,0.666,0.296)*grain,0.37,0.44);}
    if(id==10){return mat(mix(vec3f(0.231,0.046,0.03),vec3f(0.656,0.192,0.09),smoothstep(0.,0.155,length(p.xy))),0.31,0.36);}
    if(id==11){return matb(red*grain,0.62,0.51,0.15,32.);}
    if(id==12){return Mat(vec3f(0.834,0.044,0.018),0.77,0.35,0.07,0.13,35.);}
    if(id==13){return matb(mint*grain*(0.91+0.09*cos(215.*p.y)),0.58,0.47,0.24,34.);}
    if(id==14){return matb(select(vec3f(0.846,0.524,0.246),red,scene==4)*grain,0.53,0.48,0.14,41.);}
    if(id==15){return matb(vec3f(0.924,0.317,0.217)*grain,0.39,0.41,0.16,26.);}
    if(id==16){return matb(vec3f(0.326,0.11,0.078)*grain,0.48,0.33,0.28,37.);}
    if(id==17){return matb(vec3f(0.513,0.074,0.055)*grain,0.65,0.49,0.18,49.);}
    if(id==18){return matb(vec3f(0.235,0.134,0.218)*grain,0.31,0.26,0.15,22.);}
    if(id==20){return Mat(mint*grain,0.41,0.33,0.5*smoothstep(0.71,1.,cos(p.y*8.-4.*T())),0.19,42.);}
    return Mat(gold*grain,0.48,0.38,0.22*smoothstep(0.8,1.,cos(11.*p.x+T()*3.)),0.16,38.);
}
fn tint(scene:i32)->vec3f {
    return select(vec3f(0.078,0.028,0.026),vec3f(0.021,0.043,0.062),scene==0 || scene==5 || scene>=9);
}
