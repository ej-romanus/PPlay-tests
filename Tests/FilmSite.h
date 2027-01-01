#pragma once
#include <algorithm>
#include <arpa/inet.h>
#include <atomic>
#include <chrono>
#include <cerrno>
#include <cstdio>
#include <map>
#include <mutex>
#include <netinet/in.h>
#include <string>
#include <sys/socket.h>
#include <thread>
#include <unistd.h>
#include <vector>

/// A web site with one file, or a few, which can be as slow and as awkward as real ones. Any part can be asked for.
class FilmSite {
public:
    std::atomic<int> speed{0};               // bytes a second for each connection, or 0 for as fast as it goes
    std::atomic<size_t> stops{0}, resumes{0};        // it sends nothing that lies between those two places, until they are changed
    std::atomic<int> refusals{0};            // so many more requests get "busy, come back in two seconds"
    std::atomic<int> most{0};                // it serves so many requests at once and refuses the others like that, or 0 for all of them
    std::atomic<int> refused{0};             // how many those were
    std::atomic<int> thinks{0};              // milliseconds before each answer
    std::atomic<int> mutes{0};               // every so many requests one gets no answer at all, as from real sites
    std::atomic<int> halves{0};              // and one stops in the middle
    std::atomic<int> quiet{0};               // how many of both there were
    std::atomic<bool> hidesLength{false};
    std::atomic<bool> onlyWhole{false};      // sends all of the file, whatever part is asked for
    std::atomic<bool> endless{false};        // so too, and doesn't say how long it is
    std::map<std::string,std::string> others;        // more files, by name. Fill it before anyone asks
    std::atomic<int> asked{0}, open{0};      // requests so far, and those it is still sending to
    std::atomic<long long> sent{0};

    explicit FilmSite(std::string file) : data(std::move(file)) {
        listener=socket(AF_INET,SOCK_STREAM,0);
        sockaddr_in a{};
        a.sin_family=AF_INET; a.sin_addr.s_addr=htonl(INADDR_LOOPBACK);
        socklen_t n=sizeof a;
        if (bind(listener,(sockaddr *)&a,n) || listen(listener,16) || getsockname(listener,(sockaddr *)&a,&n)) return;
        port=ntohs(a.sin_port);
        door=std::thread([this] {
            for (int visitor;(visitor=accept(listener,nullptr,nullptr))>=0;) {
                std::lock_guard<std::mutex> hold(lock);
                rooms.emplace_back([this,visitor] { welcome(visitor); close(visitor); });
            }
        });
    }
    ~FilmSite() {
        closing=true;
        shutdown(listener,SHUT_RDWR);
        close(listener);
        if (door.joinable()) door.join();
        for (auto &room : rooms) room.join();
    }
    /// Not 127.0.0.1, which stands for a torrent.
    std::string link(const std::string &name="film") const { return "http://localhost:"+std::to_string(port)+"/"+name; }

private:
    const std::string data;
    int listener=-1, port=0;
    std::thread door;
    std::mutex lock;
    std::vector<std::thread> rooms;
    std::atomic<bool> closing{false};
    std::atomic<int> guests{0};

    static bool give(int to,const char *bytes,size_t n) {
        while (n) {
            const ssize_t k=send(to,bytes,n,0);
            if (k<=0) return false;
            bytes+=k; n-=(size_t)k;
        }
        return true;
    }
    /// Until the visitor hangs up.
    void stayQuiet(int visitor) {
        quiet++;
        const timeval glance{0,50000};
        setsockopt(visitor,SOL_SOCKET,SO_RCVTIMEO,&glance,sizeof glance);
        char part[256];
        for (ssize_t n=1;n && !closing;) if ((n=recv(visitor,part,sizeof part,0))<0 && errno!=EAGAIN && errno!=EWOULDBLOCK) return;
    }
    void welcome(int visitor) {
        const int yes=1;
        setsockopt(visitor,SOL_SOCKET,SO_NOSIGPIPE,&yes,sizeof yes);
        const timeval silence{5,0};
        setsockopt(visitor,SOL_SOCKET,SO_RCVTIMEO,&silence,sizeof silence);
        const int room=32<<10;                       // so that what it sent is about what has arrived
        setsockopt(visitor,SOL_SOCKET,SO_SNDBUF,&room,sizeof room);
        std::string head;
        char part[4096];
        while (head.find("\r\n\r\n")==std::string::npos) {
            const ssize_t n=recv(visitor,part,sizeof part,0);
            if (n<=0) return;
            head.append(part,(size_t)n);
        }
        const int number=++asked;
        if (const int every=mutes; every && number%every==0) {
            stayQuiet(visitor);
            return;
        }
        // One that is just over still counts for a moment.
        struct Guest { std::atomic<int> &all; ~Guest() { all--; } } guest{guests};
        for (int i=0;++guests>most && most;i++) {
            if (i==30) {
                refused++;
                const std::string busy="HTTP/1.1 503 Busy\r\nContent-Length: 0\r\nConnection: close\r\n\r\n";
                give(visitor,busy.data(),busy.size());
                return;
            }
            guests--;
            std::this_thread::sleep_for(std::chrono::milliseconds(10));
        }
        if (thinks) std::this_thread::sleep_for(std::chrono::milliseconds(thinks));
        const int every=halves;
        const bool breaks=every && number%every==0;
        if (refusals>0) {
            refusals--;
            const std::string busy="HTTP/1.1 503 Busy\r\nRetry-After: 2\r\nContent-Length: 0\r\nConnection: close\r\n\r\n";
            give(visitor,busy.data(),busy.size());
            return;
        }
        const size_t name=head.find('/')+1;
        const auto other=others.find(head.substr(name,head.find(' ',name)-name));
        const std::string &data=other==others.end() ? this->data : other->second;
        unsigned long long from=0,to=data.size()-1;
        for (auto name : {"\nRange: bytes=","\nrange: bytes="}) {
            const size_t at=head.find(name);
            if (at!=std::string::npos && !onlyWhole && !endless) sscanf(head.c_str()+at+14,"%llu-%llu",&from,&to);
        }
        to=std::min<unsigned long long>(to,data.size()-1);
        if (from>to) return;
        const std::string range="bytes "+std::to_string(from)+"-"+std::to_string(to)+"/"+(hidesLength ? "*" : std::to_string(data.size()));
        const std::string answer=endless ? "HTTP/1.1 200 OK\r\nConnection: close\r\n\r\n" :
            onlyWhole ? "HTTP/1.1 200 OK\r\nContent-Length: "+std::to_string(data.size())+"\r\nConnection: close\r\n\r\n" : "HTTP/1.1 206 Partial Content\r\nContent-Range: "+range+"\r\nContent-Length: "+std::to_string(to+1-from)+"\r\nConnection: close\r\n\r\n";
        if (!give(visitor,answer.data(),answer.size())) return;
        open++;
        for (size_t at=from;at<=to && !closing;) {
            if (at>=stops && at<resumes) { std::this_thread::sleep_for(std::chrono::milliseconds(10)); continue; }
            if (breaks && at-from>(to-from)/2) { stayQuiet(visitor); break; }
            const size_t n=std::min<size_t>(16384,to+1-at);
            if (!give(visitor,data.data()+at,n)) break;
            at+=n; sent+=(long long)n;
            if (const int pace=speed) std::this_thread::sleep_for(std::chrono::microseconds(n*1000000/(size_t)pace));
        }
        open--;
    }
};
