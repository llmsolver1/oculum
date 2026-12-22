// Sectioned specimens. The cut faces look along +z.
fn longBone(p:vec3f)->vec2f {
    let q=vec3f(p.x-.052*cos(3.1*p.y),p.y,p.z);
    let shaft=sd_cone_cap(q,vec3f(0.,-.73,0.),vec3f(0.,.74,0.),.126,.104);
    let flare=sd_cone_cap(q,vec3f(0.,-.49,0.),vec3f(0.,-.84,0.),.109,.199);
    let condyle=sd_ell(vec3f(abs(q.x)-.123,q.y+.883,q.z+.024),vec3f(.134,.17,.19));
    let neck=sd_cone_cap(q,vec3f(-.044,.733,0.),vec3f(.229,.903,0.),.144,.111);
    let head=length(q-vec3f(.259,.917,0.))-.161;
    let ridge=sd_ell(q-vec3f(-.113,.783,0.),vec3f(.128,.187,.136));
    let lower=smin(flare,condyle,.069);
    let upper=smin(smin(neck,ridge,.052),head,.041);
    let shell=smin(shaft,min(lower,upper),.094);
    let depth=.047-.024*smoothstep(.45,.83,abs(p.y));
    var id=select(1.,2.,shell< -depth);
    if(id==2.&&abs(p.y)>.62){
        let weave=sin(q.x*83.+q.y*42.)*sin(q.y*66.-q.x*38.);
        id=select(3.,4.,abs(weave)<.215);
    }
    if(((head<.004&&q.y>.857&&q.x>.146)||(condyle<.005&&p.y< -.93))&&shell> -.016){id=5.;}
    return vec2f(max(shell,p.z),id);
}

fn marrow(p:vec3f)->vec2f {
    let q=vec3f(p.x+.046*sin(4.*p.y),p.y,p.z);
    let shaft=sd_cyl_y(q,.918,.604);
    let r=length(q.xz);
    var h=vec2f(max(max(shaft,.469-r),p.z-.052),1.);
    let fat=sd_cyl_y(q,.892,.469);
    let edge=.068+.058*sin(6.*p.y+3.*p.x);
    let bed=max(fat,p.z+edge);
    h=U2(h,vec2f(bed,2.));
    let centre=.116*sin(3.*p.y);
    let throb=.008*pulse(.48*p.y)-.004;
    let artery=length(vec2f(q.x-centre,q.z+edge-.038))-.057-throb;
    let vein=length(vec2f(q.x-centre-.129,q.z+edge-.026))-.077;
    let row=clamp(round(p.y/.42),-1.,1.);
    let branch=sd_cone_cap(q,vec3f(.116*sin(1.26*row),.42*row,-.046),vec3f(-.382,.42*row+.219,-.049),.038,.017);
    h=U2(h,vec2f(max(smin(artery,branch,.038),abs(p.y)-.927),3.));
    h=U2(h,vec2f(max(vein,abs(p.y)-.914),4.));
    return vec2f(.71*h.x,h.y);
}

fn cancellous(p:vec3f)->vec2f {
    // Interconnected plates with perforations, sampled in a gently
    // distorted periodic field. Keep the struts continuous across cells.
    let q=p*7.+.32*sin(p.yzx*4.);
    let g=dot(sin(q),cos(q.zxy));
    let bounds=sd_box(p,vec3f(.856,.775,.597),.086);
    let plate=max((abs(g)-.36)*.048,bounds);
    let bed=sd_box(p+vec3f(0.,0.,.318),vec3f(.829,.751,.271),.092);
    let fat=length(p-.173*round(p/.173))-.084;
    let cells=max(fat,bed);
    let tissue=smin(cells,bed+.058,.035);
    var h=U2(vec2f(plate,select(1.,2.,abs(g)>.29&&bounds< -.004)),vec2f(tissue,3.));
    let cortex=sd_box(p-vec3f(.843,0.,0.),vec3f(.138,.781,.608),.043);
    h=U2(h,vec2f(cortex,4.));
    return h;
}

fn osteon(p:vec3f)->vec2f {
    let r=length(p.xy);
    let slope=.081*p.x;
    let face=.395+slope-.13*smoothstep(.29,.83,r);
    let cylinder=max(r-.875,max(.201-r,max(p.z-face,-p.z-.538)));
    let line=fract((r-.201)*10.4);
    let ridges=.006*cos(6.283185*line);
    var h=vec2f(.84*(cylinder+ridges),select(1.,2.,r>.84));
    let k=clamp(round((r-.29)/.19),0.,2.);
    let a=atan2(p.y,p.x+.00001)+k*.68;
    let sector=round(a*1.909859)*.523599-k*.68;
    let q=rot(-sector)*p.xy;
    let lacuna=sd_ell(vec3f(q.x-.29-.19*k,q.y,p.z-face),vec3f(.019,.052,.016));
    h=U2(h,vec2f(lacuna,3.));
    let vessel=sd_cyl_y(vec3f(p.x+.092,p.z-.055,p.y),.672,.073+.004*sin(6.*T()));
    let vein=sd_cyl_y(vec3f(p.x-.092,p.z+.022,p.y-.024),.608,.091);
    h=U2(h,vec2f(vessel,4.));
    return U2(h,vec2f(vein,5.));
}

fn osteocyte(p:vec3f)->vec2f {
    let q=vec3f(p.x*.81,p.y*1.15,p.z);
    let a=atan2(q.y,q.x+.00001);
    let b=round(a*1.909859)*.523599;
    let v=rot(-b)*q.xy;
    let tip=.741+.105*sin(5.*b);
    let arm=vec3f(v.x,v.y-.039*sin(8.*v.x+3.*b),q.z+.078*sin(4.*b)*v.x);
    let stalk=sd_cone_cap(arm,vec3f(.163,0.,0.),vec3f(tip,0.,0.),.056,.014);
    let twig=sd_cone_cap(arm,vec3f(.436,0.,0.),vec3f(tip-.052,.134,.045),.024,.01);
    let body=sd_ell(q,vec3f(.319,.218,.148));
    let process=min(stalk,twig);
    let cell=smin(body,process,.064);
    var h=vec2f(max(cell,p.z-.051),select(1.,2.,process<body));
    h=U2(h,vec2f(sd_ell(q-vec3f(-.032,0.,.037),vec3f(.174,.121,.092)),3.));
    let block=sd_box(p+vec3f(0.,0.,.203),vec3f(.996,.81,.192),.076);
    h=U2(h,vec2f(max(block,.043-cell),4.));
    return vec2f(.67*h.x,h.y);
}

fn sdf(p:vec3f,scene:i32)->vec2f {
    if(length(p)>1.43){return vec2f(length(p)-1.4,1.);}
    switch scene {
        case 0:{return longBone(p);}
        case 1:{return marrow(p);}
        case 2:{return cancellous(p);}
        case 3:{return osteon(p);}
        default:{return osteocyte(p);}
    }
}

fn paint(id:i32,p:vec3f,n:vec3f,scene:i32)->Mat {
    let bone=vec3f(.875,.672,.416);
    let fat=vec3f(.934,.485,.081);
    let red=vec3f(.617,.041,.025);
    let vein=vec3f(.118,.107,.232);
    let lining=vec3f(.988,.844,.619);
    let grain=fbm(p*vec3f(23.,12.,31.));
    var c=bone;
    if(scene==0){
        if(id==2){c=fat;}
        if(id==3){c=vec3f(.476,.124,.062);}
        if(id==4){c=lining;}
        if(id==5){c=vec3f(.603,.829,.808);}
    }
    if(scene==1){
        if(id==2){c=fat*(.56+.59*smoothstep(.19,.62,noise3(p*29.)));}
        if(id==3){c=red;}
        if(id==4){c=vein;}
    }
    if(scene==2){
        if(id==2){c=lining;}
        if(id==3){c=vec3f(.55,.088,.048);}
        if(id==4){c=bone*(.84+.104*cos(p.x*126.+grain));}
    }
    if(scene==3){
        let r=length(p.xy)+.01*grain;
        c=bone*(.86+.15*cos(65.345*r)+.062*cos(130.69*r));
        if(id==2){c=vec3f(.461,.235,.12);}
        if(id==3){c=vein;}
        if(id==4){c=red;}
        if(id==5){c=vec3f(.065,.19,.319);}
    }
    if(scene==4){
        if(id==1){c=vec3f(.051,.451,.389);}
        if(id==2){c=vec3f(.104,.655,.542);}
        if(id==3){c=vec3f(.164,.069,.31);}
    }
    let wet=(scene==1&&id>=3)||(scene==3&&id>=4)||(scene==4&&id<4)||(scene==0&&id==5);
    return matb(c*(.76+.46*grain),select(.25,.68,wet),.39,select(.23,.095,wet),19.);
}
fn tint(scene:i32)->vec3f {return select(vec3f(.051,.028,.017),vec3f(.016,.038,.041),scene>=3);}
