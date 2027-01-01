#pragma once
// Hands out a film's bytes in any order, and fetches them in stretches that grow while they are read one after another.
// A film that is read straight through needs few requests this way, and one that is searched fetches little for nothing.
#include <algorithm>
#include <atomic>
#include <condition_variable>
#include <cstdint>
#include <cstring>
#include <functional>
#include <memory>
#include <mutex>
#include <string>
#include <thread>
#include <vector>

namespace film {
using Wanted=std::function<bool()>;
class Input {
public:
    virtual ~Input()=default;
    // 0 when nobody knows, and then it can only be read in order.
    virtual uint64_t size() const=0;
    // How many bytes there were, at least one. 0 at the end, and -1 when they can't be had or nobody wants them any more.
    virtual int64_t read(uint64_t at,uint8_t *to,size_t most,const Wanted &wanted)=0;
    virtual void drop()=0;
    // The next thing to be read is somewhere else, so nothing more has to come from here.
    virtual void leave() {}
    // What is read next lies between these two places. The second is 0 when nobody knows where it ends.
    virtual void comes(uint64_t,uint64_t) {}
    std::string url;                 // where it really was, if the server sent us on
};

class Bytes : public Input {
public:
    // Gives what arrives, in order, and returns once it is all there or can't be had. Runs on threads of its own.
    using Fetch=std::function<bool(uint64_t at,uint64_t count,const std::function<void(const uint8_t *,size_t)> &give,const Wanted &wanted)>;
    static constexpr uint64_t kFirst=512<<10, kMost=12<<20, kHeld=48<<20;

    Bytes(uint64_t size,Fetch fetch) : whole(size), fetch(std::make_shared<Fetch>(std::move(fetch))) {}
    ~Bytes() override { drop(); }
    Bytes(const Bytes &)=delete;
    Bytes &operator=(const Bytes &)=delete;

    uint64_t size() const override { return whole; }
    int64_t read(uint64_t at,uint8_t *to,size_t most,const Wanted &wanted) override {
        if (at>=whole) return 0;
        most=(size_t)std::min<uint64_t>(most,whole-at);
        if (!most) return 0;
        std::shared_ptr<Stretch> s=find(at);
        if (!s) {
            uint64_t next=kFirst;
            for (auto &one : all) if (one->at+one->size==at) next=std::min(kMost,one->size*4);
            // A place that is known goes out in one request. In steps that grow, each would wait for an answer of its own.
            if (at+(1<<20)>=soon && at<until) next=std::max(next,std::min(kHeld/2,until-at));
            s=start(at,next);
        }
        s->used=++uses;
        const uint64_t inside=at-s->at;
        // The next one starts early enough that nobody waits for it: a server can take a second to answer.
        if (inside>=s->size/2 && s->at+s->size<whole && !find(s->at+s->size)) start(s->at+s->size,std::min(kMost,s->size*4));
        std::unique_lock<std::mutex> hold(s->lock);
        while (s->have.size()<=inside) {
            if (s->ended) {
                hold.unlock();
                forget(s);
                return -1;
            }
            s->more.wait_for(hold,std::chrono::milliseconds(100));
            if (s->have.size()>inside) break;
            hold.unlock();
            const bool go=!wanted || wanted();
            hold.lock();
            if (!go) return -1;
        }
        const size_t n=std::min<size_t>(most,s->have.size()-(size_t)inside);
        memcpy(to,s->have.data()+inside,n);
        return (int64_t)n;
    }
    // Stops whatever is still on its way.
    void drop() override { for (auto &s : all) s->stopped=true; all.clear(); }
    void leave() override {
        soon=until=0;
        leave(nullptr);
    }
    // What is on its way for somewhere else would only take up the line. A stretch that brings this place goes on.
    void comes(uint64_t from,uint64_t to) override {
        soon=from; until=to;
        leave(find(from));
    }

private:
    struct Stretch {
        uint64_t at,size,used=0;
        std::string have;
        bool ended=false;
        std::atomic<bool> stopped{false};
        std::mutex lock;
        std::condition_variable more;
    };
    const uint64_t whole;
    std::shared_ptr<Fetch> fetch;
    std::vector<std::shared_ptr<Stretch>> all;
    uint64_t uses=0, soon=0, until=0;

    void leave(const std::shared_ptr<Stretch> &but) {
        const auto now=all;
        for (auto &s : now) {
            if (s==but) continue;
            std::unique_lock<std::mutex> hold(s->lock);
            const bool ended=s->ended;
            hold.unlock();
            if (!ended) forget(s);
        }
    }
    std::shared_ptr<Stretch> find(uint64_t at) const {
        for (auto &s : all) if (at>=s->at && at<s->at+s->size) return s;
        return nullptr;
    }
    void forget(const std::shared_ptr<Stretch> &s) { s->stopped=true; all.erase(std::remove(all.begin(),all.end(),s),all.end()); }
    std::shared_ptr<Stretch> start(uint64_t at,uint64_t size) {
        auto s=std::make_shared<Stretch>();
        s->at=at; s->size=std::min(size,whole-at); s->used=++uses;
        for (auto &one : all) if (one->at>at) s->size=std::min(s->size,one->at-at);
        // An MP4 can keep its picture and each sound in places of their own.
        auto held=[&]{ uint64_t n=s->size; for (auto &one : all) n+=one->size; return n; };
        while (!all.empty() && (all.size()>=12 || held()>kHeld)) forget(*std::min_element(all.begin(),all.end(),[](auto &a,auto &b){ return a->used<b->used; }));
        all.push_back(s);
        s->have.reserve((size_t)s->size);
        std::thread([s,fetch=fetch] {
            (*fetch)(s->at,s->size,[&](const uint8_t *p,size_t n) {
                std::lock_guard<std::mutex> hold(s->lock);
                s->have.append((const char *)p,std::min<size_t>(n,(size_t)s->size-s->have.size()));
                s->more.notify_all();
            },[&]{ return !s->stopped; });
            std::lock_guard<std::mutex> hold(s->lock);
            s->ended=true;
            s->more.notify_all();
        }).detach();
        return s;
    }
};

// What only comes in order, like a live stream or one part of a film that is sent in parts. It arrives in the background.
class Flow : public Input {
public:
    // Gives what arrives, until there is no more or give says no. Whether it came to its end. Runs on a thread of its own.
    using Fetch=std::function<bool(const std::function<bool(const uint8_t *,size_t)> &give,const Wanted &wanted)>;
    // One that is kept can be read again from anywhere. Of the others only the last bit stays.
    Flow(Fetch fetch,bool keeps) : flow(std::make_shared<State>()) {
        flow->keeps=keeps;
        std::thread([flow=flow,fetch=std::move(fetch)] {
            const bool worked=fetch([&](const uint8_t *p,size_t n) {
                std::unique_lock<std::mutex> hold(flow->lock);
                // Whoever sends it can wait, up to a point.
                while (!flow->keeps && !flow->stopped && flow->have.size()>kAhead+kBehind) flow->changed.wait_for(hold,std::chrono::milliseconds(200));
                if (flow->stopped || flow->have.size()+n>kLargest) return false;
                flow->have.append((const char *)p,n);
                flow->changed.notify_all();
                return true;
            },[&]{ return !flow->stopped; });
            std::lock_guard<std::mutex> hold(flow->lock);
            flow->ended=true; flow->worked=worked;
            flow->changed.notify_all();
        }).detach();
    }
    ~Flow() override { drop(); }
    Flow(const Flow &)=delete;
    Flow &operator=(const Flow &)=delete;

    uint64_t size() const override { return 0; }
    int64_t read(uint64_t at,uint8_t *to,size_t most,const Wanted &wanted) override {
        std::unique_lock<std::mutex> hold(flow->lock);
        if (at<flow->gone) return -1;
        while (at>=flow->gone+flow->have.size()) {
            if (flow->ended) return flow->worked ? 0 : -1;
            flow->changed.wait_for(hold,std::chrono::milliseconds(100));
            hold.unlock();
            const bool go=!wanted || wanted();
            hold.lock();
            if (!go || flow->stopped) return -1;
        }
        const size_t inside=(size_t)(at-flow->gone), n=std::min(most,flow->have.size()-inside);
        memcpy(to,flow->have.data()+inside,n);
        if (!flow->keeps && inside>2*kBehind) {
            flow->have.erase(0,inside-kBehind);
            flow->gone+=inside-kBehind;
            flow->changed.notify_all();
        }
        return (int64_t)n;
    }
    void drop() override { flow->stopped=true; }

private:
    static constexpr size_t kBehind=1<<20, kAhead=16<<20, kLargest=256u<<20;
    struct State {
        std::string have;
        uint64_t gone=0;                 // how much of the start is let go of
        bool keeps=false,ended=false,worked=false;
        std::atomic<bool> stopped{false};
        std::mutex lock;
        std::condition_variable changed;
    };
    std::shared_ptr<State> flow;
};
}
