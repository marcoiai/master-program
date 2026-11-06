//! macOS utun adapter. Owns a newly allocated interface; never reuses another VPN.
use std::{fs::File, io::{self,Read,Write}, os::fd::{AsRawFd,FromRawFd}, process::Command};
pub struct Tun(File);
impl Read for Tun {
    fn read(&mut self,out:&mut [u8])->io::Result<usize>{
        let mut wire=vec![0;out.len()+4];let n=self.0.read(&mut wire)?;
        if n<4||wire[..4]!=(libc::AF_INET6 as u32).to_be_bytes(){return Err(io::ErrorKind::WouldBlock.into());}
        out[..n-4].copy_from_slice(&wire[4..n]);Ok(n-4)
    }
}
impl Write for Tun {
    fn write(&mut self,packet:&[u8])->io::Result<usize>{
        let mut wire=(libc::AF_INET6 as u32).to_be_bytes().to_vec();wire.extend_from_slice(packet);
        if self.0.write(&wire)?!=wire.len(){return Err(io::ErrorKind::WriteZero.into());}Ok(packet.len())
    }
    fn flush(&mut self)->io::Result<()>{Ok(())}
}
fn command(program:&str,args:&[&str])->io::Result<()> {
    let output=Command::new(program).args(args).output()?;
    if output.status.success(){Ok(())}else{Err(io::Error::other(String::from_utf8_lossy(&output.stderr).to_string()))}
}
pub fn open(requested:&str,own:[u8;16])->io::Result<Tun>{
    if requested!="utun"{return Err(io::Error::new(io::ErrorKind::InvalidInput,"macOS: use utun for automatic interface allocation"));}
    let fd=unsafe{libc::socket(libc::PF_SYSTEM,libc::SOCK_DGRAM,libc::SYSPROTO_CONTROL)};
    if fd<0{return Err(io::Error::last_os_error());}
    let file=unsafe{File::from_raw_fd(fd)};
    let mut info:libc::ctl_info=unsafe{std::mem::zeroed()};
    for (i,b) in b"com.apple.net.utun_control".iter().enumerate(){info.ctl_name[i]=*b as libc::c_char;}
    if unsafe{libc::ioctl(fd,libc::CTLIOCGINFO,&mut info)}<0{return Err(io::Error::last_os_error());}
    let mut address:libc::sockaddr_ctl=unsafe{std::mem::zeroed()};
    address.sc_len=std::mem::size_of_val(&address) as u8;address.sc_family=libc::AF_SYSTEM as u8;
    address.ss_sysaddr=libc::AF_SYS_CONTROL as u16;address.sc_id=info.ctl_id;
    if unsafe{libc::connect(fd,&address as *const _ as *const libc::sockaddr,std::mem::size_of_val(&address) as libc::socklen_t)}<0{return Err(io::Error::last_os_error());}
    let mut name=[0u8;64];let mut len=name.len() as libc::socklen_t;
    if unsafe{libc::getsockopt(fd,libc::SYSPROTO_CONTROL,libc::UTUN_OPT_IFNAME,name.as_mut_ptr() as *mut libc::c_void,&mut len)}<0{return Err(io::Error::last_os_error());}
    let name=std::str::from_utf8(&name[..name.iter().position(|b|*b==0).unwrap_or(name.len())]).map_err(|_|io::ErrorKind::InvalidData)?;
    let ip=std::net::Ipv6Addr::from(own).to_string();
    command("/sbin/ifconfig",&[name,"inet6",&ip,"prefixlen","64","mtu","1280","up"])?;
    command("/sbin/route",&["-n","add","-inet6","-host","ff15::1732","-interface",name])?;
    let flags=unsafe{libc::fcntl(file.as_raw_fd(),libc::F_GETFL)};
    if flags<0||unsafe{libc::fcntl(file.as_raw_fd(),libc::F_SETFL,flags|libc::O_NONBLOCK)}<0{return Err(io::Error::last_os_error());}
    eprintln!("created {name} address {ip}; owned until process exits");
    Ok(Tun(file))
}
