// Each entry pairs an everyday task with an editable instruction and example input.
globalThis.Daybook = (() => {
  const scenes = {
    office:["办公", "Work"], create:["自媒体", "Content"], study:["学习", "Study"],
    life:["生活", "Everyday"], shop:["小店经营", "Small business"]
  };
  const rows = [
    ["weekly","office","把零散记录写成周报","按成果、卡点和下周计划整理周报。保留原始数字，把待确认的事单列。","完成 12 次访谈，报告等复核，下周整理建议",
      "Turn notes into a weekly report","Group notes into results, blockers and next steps. Keep figures intact and flag uncertainties.","12 interviews done, report pending review, summarize suggestions next week"],
    ["slides","office","列一份汇报 PPT 大纲","根据主题和听众设计 6 页幻灯片。每页给出一句标题、三个要点和配图建议。","给新同事介绍客服流程，讲 10 分钟",
      "Outline a slide deck","Plan six slides for the topic and audience. Give each a headline, three points and a visual suggestion.","Explain support workflows to new hires in ten minutes"],
    ["meeting","office","从会议记录提取待办","先列会议决定，再用表格列出任务、负责人和截止时间。没有提到的内容标为待确认。","小李周五交初稿，评审时间还没定",
      "Extract meeting actions","List decisions, then make a table of tasks, owners and deadlines. Mark missing details as unconfirmed.","Lee to deliver draft by Friday, review date undecided"],
    ["post","create","写小红书文案","根据真实经历写 3 个标题和一篇口语化笔记。开头说清看点，结尾留一个具体问题，不虚构体验。","第一次阳台种番茄，三棵苗活了两棵",
      "Draft a social post","Use my experience to write three headlines and a conversational post. Open with a hook and close with a question. Do not invent experiences.","My first balcony tomatoes, two out of three seedlings survived"],
    ["video","create","做一份抖音短视频脚本","设计 30 秒短视频。用表格列出每段的时长、画面、口播和字幕，前 3 秒展示结果。","用一个鞋盒收纳桌上的杂物",
      "Script a short video","Plan a 30-second video. Show the result in the first three seconds. Tabulate timings, shots, narration and captions.","Organize a messy desk using a shoebox"],
    ["ideas","create","安排一周选题","围绕受众最关心的问题规划七天内容，每天给一个标题、切入角度和需要准备的素材。","面向租房上班族的快手晚餐",
      "Plan a week of posts","Plan seven days of posts around audience questions. Give a title, angle and materials for each day.","Quick dinners for busy renters"],
    ["quiz","study","把笔记变成自测题","根据笔记出五道从易到难的自测题。先列问题，在末尾另附答案和对应的笔记依据。","光合作用利用光能，把二氧化碳和水转化为有机物，并释放氧气。",
      "Quiz me on my notes","Create five increasingly difficult questions based on the notes. Put answers and supporting excerpts at the end.","Photosynthesis uses light energy to convert carbon dioxide and water into organic matter and releases oxygen."],
    ["explain","study","用生活例子讲懂难点","先用一句话解释概念，再用生活中的例子分步说明。指出类比的局限，最后问我一道检验理解的问题。","什么是复利？",
      "Explain a tricky concept","Define the concept in one sentence, walk through an everyday analogy, explain its limits and ask a comprehension question.","How does compound interest work?"],
    ["plan","study","制定复习计划","根据考试日期、薄弱项和可用时间列出每天的练习内容，穿插回顾和模拟测试，留出机动时间。","两周后英语考试，每晚 40 分钟，听力较弱",
      "Build a revision plan","Make a daily schedule based on time, exam date and weak spots. Include review, practice tests and buffer time.","English exam in two weeks, 40 minutes each evening, weak listening"],
    ["food","life","用冰箱里的食材搭配晚餐","优先用现有食材安排两套晚餐，列出分量、步骤和用时，需要额外购买的食材单独列出。","两人份，有鸡蛋、番茄、豆腐，半小时内做好",
      "Make dinner with what I have","Suggest two dinners using available ingredients. List quantities, steps and timing, separating any extras to buy.","Two people, eggs, tomatoes and tofu, under 30 minutes"],
    ["trip","life","制定周末旅行计划","按区域安排轻松的行程，给出每段交通建议和雨天备选。需要核实的票价、预约及开放时间单列。","杭州两天，带父母，尽量少走路",
      "Plan a weekend trip","Group stops by area, suggest transport and rainy-day options. Flag prices, booking rules and hours to check.","Two days in Hangzhou with parents, minimal walking"],
    ["compare","life","比较几款商品","把我给的商品参数放进对照表，按预算和使用习惯解释取舍。标出缺失信息，不编造规格。","耳机 A 199 元，续航 6 小时；B 269 元，续航 8 小时，有降噪。预算 300 元，地铁通勤。",
      "Compare products","Compare the supplied specifications in a table. Explain tradeoffs for my budget and needs and flag missing information.","Headphones A cost $60 and last 6 hours. B cost $85 and last 8 hours with noise cancellation. Subway commute, $90 budget."],
    ["listing","shop","写商品详情页","用买家关心的问题组织商品介绍，给出标题、三个卖点和常见问答。仅使用提供的事实。","手工帆布包，宽 32 厘米，可水洗",
      "Write a product listing","Use buyer questions to structure a title, three benefits and FAQs. Use only supplied facts.","Handmade canvas bag, 32 cm wide, washable"],
    ["reply","shop","回复顾客投诉","先梳理顾客的诉求，再写两版简短、真诚的回复。说明下一步，不承诺未经授权的赔偿或时间。","顾客反馈包裹晚到两天，正在联系快递",
      "Respond to a complaint","Summarize the customer's concern and write two short, sincere replies. Give next steps without unauthorized promises.","Parcel two days late, checking with courier"],
    ["promo","shop","写朋友圈活动文案","写三条不同语气的朋友圈文案，清楚写明时间、优惠和参与方式，不添加虚假的限量信息。","周六咖啡店到店第二杯半价，仅限美式",
      "Announce a promotion","Write three versions of a social update with dates, terms and how to participate. Avoid invented scarcity.","Saturday in-store offer, second Americano half price"],
    ["remind","office","礼貌地催一下进度","按我和对方的关系写两条微信消息，一条委婉，一条直接。说清我在等什么、希望何时收到回复，给对方留出调整时间的余地。","同事答应昨天给我报价单，下午三点开会要用",
      "Follow up without sounding pushy","Draft two chat messages, one gentle and one direct. Say what I need and by when. Leave room to suggest another time.","A colleague promised yesterday’s quote. I need it for a 3 pm meeting."],
    ["resume","office","把工作经历写进简历","按目标岗位挑出相关经历。每条从动作开头，写清做了什么、怎么做和结果。缺少数据就追问，不编造业绩。","应聘门店店长，带过 4 名新人，做了交接班清单",
      "Turn experience into résumé bullets","Choose experience relevant to the role. Start each bullet with an action and cover method and outcome. Ask for missing figures instead of inventing achievements.","Applying for store manager. Trained four new hires and made a shift handover checklist."],
    ["voice","create","把书面稿改成自然的口播","保留事实，把长句拆成适合说出口的短句，用斜线标出停顿。开头直接说观众遇到的问题，读起来像在和朋友聊天。","在收纳空间有限的情况下，可利用门后区域安置清洁用品。",
      "Make a script sound natural","Keep the facts, shorten sentences and mark pauses with slashes. Open with a problem viewers recognize and use a friendly conversational tone.","When storage is limited, the space behind the door can hold cleaning supplies."],
    ["headline","create","给笔记起个好标题","围绕我的内容写六个短标题，分别从具体结果、常见疑问和真实经历切入。标出最贴合正文的一个并说明原因，不夸大效果。","租房不能打孔，我用旧纸箱分层收纳了玄关的鞋子",
      "Find a headline for a post","Write six short titles using outcomes, questions or real experiences. Highlight the closest match to my post and explain why. Avoid exaggeration.","I used old cartons as shoe shelves in my rental where drilling is banned."],
    ["mistakes","study","弄懂一道错题","对照题目和我的解法，指出第一处出错的步骤。先给一个提示，再分步讲解，最后出一道类似的题让我自己试。","题目是 3(x+2)=15，我写成 3x+2=15",
      "Learn from a mistake","Compare my solution with the question. Spot the first wrong step, give a hint, then explain the reasoning. End with a similar question for practice.","For 3(x+2)=15 I wrote 3x+2=15."],
    ["english","study","陪我练英语口语","按我指定的情景和难度，用英语跟我对话。每次只问一句，等我回答后用中文指出一个可改进的地方，再继续对话。","初中水平，在咖啡店点一杯少冰拿铁",
      "Practice conversational English","Role-play the scene at my level in English. Ask one question at a time and wait for my answer. Suggest one improvement before continuing.","Beginner ordering an iced latte with less ice."],
    ["packing","life","出门前列一份行李清单","根据出行天数、天气和同行人，按随身携带、装箱、出发前检查分组列出可勾选的清单。提醒我哪些东西容易忘带。","周末带孩子去海边两天，坐高铁，预报有雨",
      "Pack for a trip","Use the duration, weather and travel companions to make a checklist for carry-on items, packed items and final checks. Flag things people often forget.","Two rainy days by the sea with children, traveling by train."],
    ["decline","life","婉拒不方便参加的邀约","按我和对方的关系，写两条简短、自然的回复。先感谢，再明确表达不能参加。不要编造理由，也不要替我约下次。","邻居邀请我周六去聚餐，那天家里有安排",
      "Politely decline an invitation","Write two short replies suited to our relationship. Thank them and clearly decline. Do not invent excuses or commit to another date.","A neighbor invited me to dinner on Saturday. I have family plans."],
    ["notice","shop","写一张门店通知","写一版贴在门口的短通知，再写一版发顾客群的消息。把变动时间、影响和恢复时间说清楚，资料里没有的内容标为待确认。","周三店内检修，上午暂停营业，下午两点恢复",
      "Write a store notice","Write a short sign for the door and a message for customers. State what changes, when and for how long. Flag missing details.","Closed on Wednesday morning for maintenance. Reopening at 2 pm."],
    ["reviews","shop","从顾客评价里找改进点","把评价按问题归类，列出每类被提到的次数和一条原话。区分好评与不满，最后给出两件可以先做的小改进。","评价一：味道好，上菜慢。评价二：等了很久才上菜。评价三：服务热情。",
      "Spot patterns in customer reviews","Group feedback by topic. Count mentions and quote one example per topic. Separate praise from complaints and suggest two small changes.","1. Good food, slow service. 2. Waited a long time for food. 3. Friendly staff."],
    ["leave","office","给领导发请假消息","写一条简短的请假申请，说清请假时段、工作安排和需要批准的事项。只用我提供的原因，不展开隐私。","周四下午有事请半天假，表格上午交，电话可以联系",
      "Request time off","Write a brief request to my manager with the dates, coverage and approval needed. Use only the reason I share and keep personal details private.","Thursday afternoon off for personal reasons. Spreadsheet due that morning. Reachable by phone."],
    ["comments","create","回复评论区的提问","用我的口吻写两条简短回复，一条直接回答，一条顺便邀请对方聊聊。没试过的事就说没试过。","有人问番茄多久浇一次水。我只在土干时浇水，没试过固定间隔",
      "Reply to a comment","Write two short replies in my voice. Answer directly in one and invite conversation in the other. Be clear about anything I haven’t tried.","Someone asked how often I water my tomatoes. I water when the soil dries out and haven’t tried a schedule."],
    ["reading","study","陪孩子读一段课文","根据课文和年级设计三个由浅入深的问题，先找原文，再说理由，最后联系生活。每次只问一题，等孩子回答后再给提示。","二年级。小松鼠把松果藏在树下。春天来了，那里冒出一棵小树苗。",
      "Read a passage together","Ask a child three age-appropriate questions about the passage. Find a detail, explain it, then relate it to daily life. Ask one at a time and wait before giving hints.","Second grade. A squirrel hid a pine nut under a tree. In spring a tiny seedling appeared there."],
    ["group","life","从家长群消息里提取待办","把群消息整理成按时间排列的清单。分清要带的东西、要交的材料和要回复的事项。标出没说清楚的时间。","周五穿校服，带水杯。明晚八点前在群里确认是否参加，回执交给老师。",
      "Organize school reminders","Turn the school message into a checklist in time order. Separate what to bring, hand in and reply to. Flag missing deadlines.","Uniform and water bottle on Friday. Confirm attendance by 8 pm tomorrow and give the form to the teacher."],
    ["inquiry","shop","回答顾客询价","先直接回答价格，再说清规格、运费和下单方式。只写已知信息，缺少的内容单列给我确认。不要擅自打折。","顾客问小号帆布包多少钱，能不能包邮。小号 39 元，运费 6 元，满 69 元包邮",
      "Answer a price inquiry","Lead with the price, then explain size, shipping and how to order. Use known facts only and list missing details separately for me. Do not invent discounts.","A customer asked the price of a small tote and whether delivery is free. $18 plus $3 shipping, free shipping from $30."]
  ];
  const questions = {
    leave:["什么时候请假？工作怎么安排？","When will you be off? What’s covered?"],
    comments:["对方问了什么？你怎么做的？","What did they ask? What did you try?"],
    reading:["几年级？想一起读哪段话？","Which grade and passage?"],
    group:["贴上去掉姓名和联系方式的群消息","Paste the message without names or contact details"],
    inquiry:["顾客怎么问的？价格和运费是多少？","What did they ask? What are the price and shipping terms?"],
    weekly:["这周做了什么？还有什么没做完？","What did you finish? What’s left?"],
    slides:["讲给谁听？讲什么、讲多久？","What’s the topic, audience and time limit?"],
    meeting:["会上定了哪些事？谁来做？","What was decided? Who will do it?"],
    post:["你想分享哪件事？有什么细节？","What happened? What stood out?"],
    video:["想拍什么？手边有哪些道具？","What are you filming? What can you use?"],
    ideas:["想给谁看？平时聊什么？","Who is your audience? What’s your topic?"],
    quiz:["想考考自己？贴一段笔记吧","Which notes should the quiz cover?"],
    explain:["哪里没听懂？","What are you stuck on?"],
    plan:["考什么？还剩几天？每天能学多久？","What’s the exam, date and daily study time?"],
    food:["几个人吃？冰箱里还剩什么？","How many people? What’s in the fridge?"],
    trip:["去哪儿？和谁去？有几天？","Where, with whom and for how long?"],
    compare:["在纠结哪几款？最看重什么？","Which options? What matters most?"],
    listing:["卖什么？尺寸、材质有哪些特点？","What are the product and key details?"],
    reply:["顾客遇到了什么？你能怎么处理？","What went wrong? What can you offer?"],
    promo:["有什么优惠？什么时候能用？","What’s the offer and when is it valid?"],
    remind:["想提醒谁？什么时候要用？","Who needs a reminder? What’s due when?"],
    resume:["想应聘什么岗位？做过哪些事？","Which job? What have you done?"],
    voice:["把想说的那段话贴在这里","What text would you like to read aloud?"],
    headline:["这篇笔记最想分享什么？","What’s the main point of your post?"],
    mistakes:["题目是什么？你是怎么算的？","What’s the question? What did you try?"],
    english:["英语什么水平？想练哪个场景？","What’s your level and practice scenario?"],
    packing:["去哪儿？待几天？天气如何？","Where, how long and what weather?"],
    decline:["谁约你做什么？方便说原因吗？","Who invited you? Any reason to share?"],
    notice:["有什么变化？什么时候恢复？","What’s changing? When will it end?"],
    reviews:["贴几条去掉个人信息的评价","Paste a few anonymized reviews"]
  };
  const followUps = {
    leave:["改得更像平时发微信，保留请假时间和工作安排。","Make this sound like a chat message. Keep the dates and coverage."],
    comments:["去掉客套话，只留一句最有用的回答。","Skip the pleasantries and keep the most useful sentence."],
    reading:["孩子答不上来的时候，怎么提示才不会直接说出答案？","How can I give a hint without revealing the answer?"],
    group:["把出门前需要检查的东西单独列一份，方便贴在门口。","Make a separate checklist to put by the door."],
    inquiry:["再写一版适合发私信的回复，价格和包邮条件一个都别漏。","Write a direct message keeping the exact price and free shipping conditions."],
    weekly:["再压缩成三句话，方便发到工作群。数字别改，没做完的事别写成已完成。","Condense this to three lines for team chat. Keep the numbers and flag unfinished work."],
    slides:["帮我写前 30 秒的开场白，直接从听众最关心的问题讲起。","Give me a 30-second opener that starts with the audience’s main concern."],
    meeting:["把还没定下来的事整理成一条群消息，方便大家逐条确认。","Turn the open questions into one team message people can answer point by point."],
    post:["开头只留一个真实细节，删掉夸张的形容词，像跟朋友聊天那样写。","Open with one real detail. Drop the hype and make it sound like a message to a friend."],
    video:["改成一个人拿手机就能拍的版本，标出每个镜头拍几秒。","Adapt this for one person with a phone and label each shot with its duration."],
    ideas:["选出最容易今天拍完的一条，列出开头、三个镜头和收尾。","Pick the easiest idea to film today. Give me an opener, three shots and an ending."],
    quiz:["一次只问一题，等我回答再讲解。答错的题最后换个问法再考一次。","Ask one question at a time and wait for my answer. Rephrase anything I miss and test me again at the end."],
    explain:["出一道生活里的小题考考我，先别给答案。","Test me with an everyday example. Hold the answer until I try."],
    plan:["如果中途少学一天，哪些任务优先保留？把调整后的计划列出来。","If I miss a day, what should I prioritize? Show the revised plan."],
    food:["尽量只用一口锅，按先后顺序写出备菜和下锅的步骤。","Use one pan if possible. Put the prep and cooking steps in order."],
    trip:["如果第二天下雨，怎么改能少走路？标出需要出发前核实的地方。","Suggest a rainy-day alternative with less walking. Flag details to check before leaving."],
    compare:["如果预算有限，哪些功能值得加钱？缺少的信息单列出来。","Which features justify paying more on a tight budget? List what we still need to check."],
    listing:["把最容易让顾客误解的地方改成三个问答，资料里没写的别猜。","Address likely misunderstandings in three questions and answers. Don’t guess missing details."],
    reply:["压缩成两句能直接发给顾客的话。没确定的退款金额、时间别承诺。","Keep it to two sentences. Avoid promising refund amounts or dates that aren’t confirmed."],
    promo:["改成一条简短的群消息，把活动时间、参与方式和限制条件说清楚。","Make it a short group message with timing, how to join and any restrictions."],
    remind:["再写一版适合发微信的，语气轻松一点，保留具体时间。","Make it suitable for a casual chat message and keep the exact timing."],
    resume:["像面试官一样针对这段经历追问我三个问题，每次只问一个。","Act as an interviewer. Ask three questions about this experience, one at a time."],
    voice:["把长句拆开，用斜杠标出适合换气的地方，读起来别像念稿。","Split long sentences. Mark pauses with slashes so it sounds natural aloud."],
    headline:["选出最贴合原文的两个标题，说说各自吸引谁，别用夸张数字。","Pick the two most faithful titles and explain who each appeals to. Avoid inflated numbers."],
    mistakes:["换一组数字出一道同类题，让我自己做。先不要提示。","Give me a similar problem with different numbers. Let me try without hints."],
    english:["把我刚才说得不自然的一句改成日常说法，再让我用新说法练一遍。","Rephrase one awkward sentence I used in everyday English and let me practice it again."],
    packing:["只留必带的，分成今晚能收好和出门前再拿两栏。","Keep only essentials. Split them into things to pack tonight and things to grab before leaving."],
    decline:["改成一句温和的回复，不编理由，也不要承诺下次一定去。","Make this one warm sentence without making up excuses or promising to attend next time."],
    notice:["改成门口能贴的三行大字，让路过的人一眼能看到时间。","Rewrite this as a three-line door sign with the hours easy to spot."],
    reviews:["挑一个本周就能改的问题，列出具体做法和怎么判断有没有改善。","Pick one issue to tackle this week. Suggest a practical change and how to measure its effect."]
  };
  // Human-written excerpts paired with the built-in examples. Never use the user's notes here.
  const previews = {
    weekly:["把这周做的事分成成果、卡点和下周计划，没定的事单独列。","本周完成 12 次访谈。报告正在等复核，时间待确认。下周整理访谈建议。",
      "Sort a week of notes into results, blockers, next steps and open questions.","Completed 12 interviews. The report is awaiting review, date unconfirmed. Next week, summarize suggestions."],
    slides:["告诉 AI 讲给谁听，拿到 6 页提纲和每页的配图建议。","第 1 页 · 接到顾客消息后先做什么？\n确认问题、记录信息、说明下一步。配一张对话流程图。",
      "Plan six slides with speaking points and visuals for your audience.","Slide 1 · A customer just wrote in. What comes first?\nClarify the issue, log the details and explain the next step. Show a flowchart."],
    meeting:["从聊天记录里找出谁负责、做什么、哪天交。","交初稿 · 小李 · 周五前\n安排评审 · 负责人和时间待确认",
      "See who agreed to do what, by when, and what’s still undecided.","Deliver draft · Lee · Friday\nSchedule review · Owner and date unconfirmed"],
    post:["把一件真实的小事写成一篇笔记，附 3 个标题备选。","第一次在阳台种番茄，三棵苗活了两棵。剩下这两棵怎么照顾才好？",
      "Turn one real experience into a conversational post with three possible titles.","My first balcony tomatoes! Two seedlings out of three survived. What should I do for the remaining two?"],
    video:["想好拍什么，再把 30 秒拆成镜头、口播和字幕。","0–3 秒 · 俯拍收拾好的桌面。\n口播「桌上那些零碎东西，都装进了这个鞋盒。」",
      "Map out a 30-second video shot by shot, with narration and captions.","0–3 s · Show the tidy desk from above.\nVoiceover “All the clutter on my desk fit in this shoebox.”"],
    ideas:["围绕同一群读者，排好未来 7 天发什么、准备什么。","周一 · 下班后一口锅能做什么？\n从少洗碗切入，拍好食材、下锅和装盘三个画面。",
      "Plan a week of posts for one audience, including what to prepare each day.","Monday · What can you cook in one pot after work?\nFocus on fewer dishes. Film ingredients, cooking and plating."],
    quiz:["把一段笔记变成 5 道练习题，做完再对答案。","第 1 题 · 光合作用需要哪些原料？\n参考答案 · 二氧化碳和水。",
      "Practice with five questions from your notes, then check the answer key.","Q1 · What raw materials does photosynthesis use?\nAnswer · Carbon dioxide and water."],
    explain:["碰到读不懂的概念，先用身边的例子讲清楚。","想象有一棵树，结的果子能种出新树。下一年，新树也结果子。这就像利息也能产生利息。",
      "Understand a tricky concept through an everyday analogy.","Imagine a tree whose fruit grows into new trees. Next season those trees bear fruit too. That’s like earning interest on interest."],
    plan:["按考试时间和薄弱项，把复习任务分到每天。","第 1 晚 · 听一遍录音 10 分钟，对照原文精听 20 分钟，复述并记录漏听的词 10 分钟。",
      "Fit revision around your exam date, available time and weaker topics.","Evening 1 · Listen for 10 minutes, follow the transcript for 20, then retell the recording and note missed words for 10."],
    food:["看看冰箱里还有什么，按人数和时间安排一顿饭。","两人晚餐 · 番茄豆腐鸡蛋汤。先炒番茄出汁，加水和豆腐煮开，再淋入蛋液煮熟。",
      "Plan a meal around the ingredients, people and time you have.","Dinner for two · Tomato, tofu and egg soup. Cook down the tomatoes, add water and tofu, then stir in beaten eggs and cook through."],
    trip:["按同行人和体力排路线，给休息和调整留出时间。","第一天 · 上午选一段西湖边的短路线，午饭后休息。下午看体力决定是否继续，出发前确认交通。",
      "Set a sightseeing pace that works for your companions and leaves room for breaks.","Day 1 · Try a short walk by West Lake in the morning. Rest after lunch and decide whether to continue. Check transport before leaving."],
    compare:["把两件商品放在一起比，看看多花的钱换来了什么。","B 多花 70 元，多 2 小时续航，还有降噪。两款都在预算内。经常坐地铁，可以先试试 B 的降噪。",
      "Compare two products against your budget and see what the extra cost buys.","B costs $25 more for two extra hours and noise cancellation. Both fit the budget. Try B’s noise cancellation for subway trips."],
    listing:["把规格写成顾客看得懂的卖点和常见问答。","手工帆布包 · 宽 32 厘米，可水洗。\n能装下电脑吗？还要确认包的高度和开口尺寸。",
      "Turn product facts into buyer-friendly benefits and frequently asked questions.","Handmade canvas tote · 32 cm wide and washable.\nWill it hold a laptop? Check the height and opening first."],
    reply:["遇到投诉，先理清顾客的诉求，再挑一种合适的回复。","抱歉让您多等了两天。我们正在和快递核实，有消息就和您联系。",
      "Understand a complaint and choose between two replies with realistic next steps.","I’m sorry you’ve been waiting two extra days. We’re checking with the courier and will update you when we hear back."],
    promo:["同一个优惠写成 3 种语气，时间和使用条件都说清楚。","周六来店里喝美式，第二杯半价。这次活动只限到店点美式哦。",
      "Try three tones for a promotion while keeping the dates and terms clear.","Coffee for two this Saturday? Get your second Americano half price. In store, Americanos only."],
    remind:["提醒对方交材料，把截止时间和原因说清楚。","下午三点开会要用报价单，方便在会前发我吗？如果时间来不及，也请提前告诉我。","Ask for overdue work with a clear reason and deadline.","Could you send the quote before our 3 pm meeting? Please let me know if you need more time."],
    resume:["用具体做过的事写简历，突出和岗位相关的经验。","带教 4 名门店新人，制作交接班清单，明确每班需要交接的事项。","Describe relevant experience with concrete examples.","Trained four new team members and created a checklist for shift handovers."],
    voice:["把书面语改成说起来顺口的短句。","家里地方小，扫把拖把没处放？看看门后，那儿也能用起来。","Turn formal writing into natural spoken lines.","Short on space? Try keeping your cleaning supplies behind the door."],
    headline:["从同一段经历里找出几个不同的标题角度。","租房不能打孔，我把旧纸箱改成了玄关鞋架","Try a few different headlines for the same story.","How I turned old cartons into a no-drill shoe rack for my rental"],
    mistakes:["找出算错的第一步，讲明原因，再练一道类似的题。","第一步漏乘了 2。括号外的 3 要乘里面每一项，所以左边是 3x + 6。","Find the first wrong step and practice a similar problem.","The 3 must multiply both terms. The left side expands to 3x + 6."],
    english:["按你的水平和场景，一次练一句英语对话。","Hi! What can I get for you today?","Practice a conversation at your level, one line at a time.","Hi! What can I get for you today?"],
    packing:["按天气、同行人和交通方式列出行李清单。","随身带好车票所需证件、儿童雨衣和备用衣物。湿衣服可以单独装袋。","Pack for the weather, travel plans and people coming along.","Keep travel documents, children’s raincoats and a change of clothes handy. Bring a bag for wet clothes."],
    decline:["礼貌地说不，保留善意，也不用编理由。","谢谢你想着我！周六家里有安排，这次就不去啦，祝大家吃得开心。","Decline kindly without making up an excuse.","Thanks for thinking of me! I have family plans on Saturday, so I’ll miss this one. Enjoy dinner!"],
    notice:["把营业时间的变化写成一眼能看懂的通知。","本周三上午店内检修，暂停营业，下午 2 点恢复营业。感谢理解。","Explain changes to your opening hours clearly.","Closed Wednesday morning for maintenance. We’ll reopen at 2 pm. Thanks for understanding."],
    reviews:["看看顾客常夸什么、反复提到哪些问题。","3 条评价中，2 条提到上菜慢。味道好和服务热情各有 1 条。","Spot recurring complaints and compliments in customer feedback.","Two of three reviews mention slow service. One praises the food and one the friendly staff."],
    leave:["请假时，把时间、交接和联系方式一起说清楚。","想请周四下午半天假，表格我会在上午交好。期间有急事可以电话联系我。","Request time off with handover and contact details.","Could I take Thursday afternoon off? I’ll submit the spreadsheet in the morning and be available by phone."],
    comments:["用自己的经验回答留言，没试过的就直说。","我一般等土干了再浇，还没试过固定隔几天浇一次。","Reply to a comment based on your own experience.","I water when the soil dries out. I haven’t tried following a fixed schedule."],
    reading:["根据孩子的年级和课文，准备几个亲子共读问题。","小松鼠把松果藏在了哪里？你猜春天的小树苗是怎么来的？","Ask age-appropriate questions about a passage you read together.","Where did the squirrel hide the pine nut? How do you think the seedling got there?"],
    group:["把群通知拆成要带的东西、要回复的事和截止时间。","明晚 8 点前在群里确认是否参加。周五穿校服、带水杯。回执交给老师，时间待确认。","Extract what to pack, when to reply and what still needs checking.","Confirm attendance by 8 pm tomorrow. Wear a uniform and bring a water bottle on Friday. Check when the form is due."],
    inquiry:["根据店里的价格和包邮规则，回复顾客询价。","小号帆布包 39 元，单买运费 6 元，一共 45 元。订单满 69 元包邮。","Answer pricing questions using your shipping terms.","The small tote costs $18 plus $3 shipping, or $21 total. Shipping is free on orders of $30 or more."],
  };
  function catalog(en = false) {
    return rows.map(([slug,category,...copy]) => {
      const [name,description,example] = copy.slice(en ? 3 : 0);
      const [summary,preview] = previews[slug].slice(en ? 2 : 0);
      return {summary,preview,slug,category,name,description,example,question:questions[slug][+en],followUp:followUps[slug][+en],label:scenes[category][+en]};
    });
  }
  const aliases = {
    leave:"请假 开会请假 调休 休假 年假 事假 leave vacation 请一天假 请半天假 请两天假 请个假 请几天假 请病假 病假 休一天 休半天",
    comments:"回复评论 回评论 评论区 粉丝留言 comment 回粉丝 回留言 怎么回评论 网友留言 留言区 comments",
    reading:"课文 陪读 阅读理解 亲子阅读 读书 reading passage 共读 亲子共读 读故事 阅读题 comprehension",
    group:"家长群 班级群 老师通知 学校通知 群消息 school reminders 上学带 老师发的 老师说 班主任 校服 家校群 家长通知 学校群 家长会 school uniform teacher",
    inquiry:"询价 报价 咨询 价格 怎么卖 多钱 问价 多少钱 包邮 运费 回顾客 回客户 客户消息 顾客消息 pricing inquiry shipping 太贵 还价 砍价 邮费 免邮 发货价格 price postage delivery",
    weekly:"周报 本周总结 周总结 工作总结 汇报 weekly report 本周工作 交周报 工作报告 周五交报告 总结工作 周工作 这周干 weekly recap",
    slides:"ppt 演示文稿 幻灯 汇报材料 presentation 做汇报 讲演稿 幻灯片大纲 slides powerpoint slideshow",
    meeting:"开会 会议记录 会议纪要 任务清单 minutes action items 开完会 会后 开了个会 开了会 会议 纪要 会上 meeting meetings",
    post:"小红书 小红书笔记 小红书文案 种草 分享 晒图 图文 social post 发笔记 晒照片 发照片 笔记文案 xhs rednote",
    video:"抖音 短视频 脚本 抖音文案 视频文案 拍视频 分镜 口播 reels 视频脚本 视频怎么拍 拍个视频 短片 video script douyin tiktok",
    ideas:"内容日历 选题 灵感 运营 content calendar 拍什么 拍点什么 发什么好 拍啥 发点啥 没灵感 创作灵感 ideas topics",
    quiz:"自测 刷题 练习题 测验 出题 flashcards 出几道题 小测验 考考我 出道题 练习一下 quiz questions",
    explain:"知识点 看不懂 通俗 科普 explain 什么是 是什么意思 看不明白 听不懂 举例 解释一下 讲一下 概念 definition concept",
    plan:"备考 复习 学习计划 复习安排 revision 考试安排 考试计划 下周考 快考试 考前复习 exam exams study",
    food:"吃什么 吃啥 晚餐 做菜 做饭 食谱 菜谱 下厨 晚饭 recipe dinner 做点啥 做啥饭 做什么菜 能做啥 今晚吃 中午吃 冰箱 食材 配菜 cook supper ingredients",
    trip:"旅游 旅行 旅游攻略 旅行攻略 出游 出行 行程规划 trip itinerary 出去玩 去哪玩 去哪里玩 自驾游 周边游 一日游 两日游 亲子游 travel sightseeing",
    compare:"购物 对比 怎么选 选购 shopping 买哪个 买哪款 买什么好 哪个好 哪个划算 哪个合适 哪个更好 二选一 比较一下 compare comparison",
    listing:"电商 商品介绍 卖点 带货 淘宝 product 商品详情 详情页 产品介绍 产品卖点 产品卖出去 产品推广 产品文案 上架 商品描述 listing",
    reply:"差评 投诉 退货 退款 售后 客服 客诉 顾客 feedback 快递没到 快递慢 没收到货 发错货 商品破损 物流慢 客户不满 complaint complaints refund returns",
    remind:"催进度 催人 催一下 催同事 跟进 催回复 follow up 不回消息 催款 催客户 催交 催促 催一催 催对方 提醒对方 reminder nudge",
    resume:"简历 求职 工作经历 应聘 resume cv 找工作 投简历 求职经历 工作经验 换工作 résumé",
    voice:"口播稿 改口播 口语化 念稿 spoken narration 说得自然 说得口语 说人话 大白话 太书面 念起来 口头表达 narrative",
    headline:"小红书标题 标题 起名 取名 headline title 取标题 拟标题 起标题 写标题 想标题 笔记标题 标题怎么写 headlines",
    mistakes:"错题 错在哪 讲题 解题 算错 wrong mistake 数学题 题怎么做 题不会 题做错 题目讲解 calculation",
    english:"学英语 英语口语 口语练习 练口语 英语对话 练英语 speaking conversation 说英文 练英文 学英文 说英语 英文口语 英文对话 练习英语 english",
    packing:"行李 打包 出门带什么 出差清单 packing baggage 出远门 要带什么 要带啥 收拾东西 收拾行李 带哪些东西 luggage suitcase pack",
    decline:"婉拒 拒绝 不想去 推掉 邀请 invitation decline 说不去 不能参加 不想参加 谢绝 回绝 推辞 邀约 invite invitations",
    notice:"通知 公告 歇业 打烊 营业时间 停业 notice sign 不开门 休息一天 暂停营业 关门 闭店 放假通知 歇两天 closure opening",
    reviews:"评价 顾客评价 评论分析 用户评价 reviews 反馈 顾客反馈 客户反馈 买家反馈 用户反馈 好评 评价分析 review ratings",
    promo:"朋友圈 促销 打折 宣传 活动推广 营销 discount 活动文案 开业活动 优惠活动 新店开业 优惠券 promotion sale"
  };
  const phrases = {
    leave:["time off","sick day"], decline:["turn down","can t attend"],
    weekly:["work summary","status report"], group:["school notice","school message"],
    meeting:["meeting notes","meeting summary"], reading:["read together"],
    packing:["packing list","what to pack"], reviews:["customer feedback"],
    remind:["follow up"], plan:["study plan"], video:["short video"],
    ideas:["content ideas"], voice:["voice over"], food:["what to eat"]
  };
  const normalize = value => value.normalize("NFKC").toLowerCase().trim();
  // Keep literal matches first. Recognize common requests locally without sending search text anywhere.
  const index = rows.map(([slug,category,zh,desc,example,en,description,sample]) => ({
    titles:normalize([zh,en].join(" ")),
    phrases:phrases[slug] || [],
    intents:normalize(aliases[slug]).split(/\s+/),
    keywords:normalize([...scenes[category],previews[slug][0],previews[slug][2],...questions[slug],zh,desc,example,en,description,sample,aliases[slug]].join(" "))
  }));
  // Ignore conversational filler only when another search term remains.
  const filler = /^(please|can|could|you|help|me|my|a|an|the|to|for|i|want|need|write|make|create|请|帮我|请帮我|我想|想要|麻烦|做一份|写一份|给我)$/;
  // Context like a platform name matters less than the task requested.
  const contextWords = new Set(["顾客","客服","回顾客","回客户","客户消息","顾客消息","咨询","小红书","抖音","朋友圈"]);
  function intentScore(entry, term) {
    const mixed = /\p{Script=Han}/u.test(term);
    let score = 0;
    for (const word of entry.intents) {
      // Match e.g. “想做个PPT” without matching “trip” inside “stripe”.
      if (term === word || (mixed && term.includes(word) &&
          (/\p{Script=Han}/u.test(word) || term.split(/[^a-z]+/).includes(word)))) {
        score = Math.max(score, (contextWords.has(word) ? 0.2 : 1) + Math.min(word.length, 8) / 10);
      }
    }
    return score;
  }
  function relevance(entry, terms) {
    let score = 0;
    for (const term of terms) {
      if (entry.titles.includes(term)) score += 5;
      else if (entry.intents.includes(term)) score += 4;
      else if (entry.keywords.includes(term)) score += 3;
      else {
        const points = intentScore(entry,term);
        if (!points) return 0;
        score += points;
      }
    }
    return score;
  }
  function recommend({en=false,saved=new Set(),seed="",shuffle,scene,query = ""}) {
    const items = catalog(en);
    const matchesScene = item => !scene || item.category === scene;
    const text = normalize(query.slice(0, 256));
    if (!text) return Storefront.order(items.filter(matchesScene),{saved,seed,shuffle});
    const words = text.match(/[\p{L}\p{N}]+/gu) || [];
    const meaningful = words.filter(term => !filler.test(term));
    const terms = meaningful.length ? meaningful : words;
    const sentence = " " + words.join(" ") + " ";
    const results = items.map((item,i) => ({
      phrase:index[i].phrases.some(phrase => sentence.includes(" " + phrase + " ")),
      item, score:relevance(index[i],terms),
      intent:terms.reduce((total,term) => total + intentScore(index[i],term),0)
    })).filter(({item}) => matchesScene(item));
    // Extra context like “关于咖啡” may not occur in the examples.
    const exact = results.some(result => result.score);
    const key = exact ? "score" : "intent";
    const ordered = results.filter(result => result.phrase || result[key] > 0)
      .sort((a,b) => Number(b.phrase) - Number(a.phrase) || b[key] - a[key])
      .map(({item}) => item);
    return {picks:ordered.slice(0,2),rest:ordered.slice(2)};
  }
  // Keep a session-only queue. Exhaust unseen templates before starting a new round.
  function rotate(ranked, seen) {
    const all = [...ranked.picks, ...ranked.rest];
    const picks = [];
    while (picks.length < Math.min(2, all.length)) {
      let pool = all.filter(item => !seen.has(item.slug));
      if (!pool.length) {
        const previous = [...seen].slice(-2);
        seen.clear();
        for (const item of picks) seen.add(item.slug);
        pool = all.filter(item => !picks.includes(item));
        pool.sort((a,b) => Number(previous.includes(a.slug)) - Number(previous.includes(b.slug)));
      }
      const next = pool.find(item => item.category !== picks[0]?.category) || pool[0];
      seen.add(next.slug);
      picks.push(next);
    }
    return {...ranked,picks,rest:all.filter(item => !picks.includes(item))};
  }
  // Only keep identifiers, so language switches always use the current text.
  function pickHistory() {
    const seen = new Set();
    const groups = [];
    let day = "", position = 0;
    return (ranked, date, step = 0) => {
      if (date !== day || !groups.length) {
        day = date;
        seen.clear();
        groups.length = position = 0;
        groups.push(ranked.picks.map(item => item.slug));
        for (const slug of groups[0]) seen.add(slug);
      } else if (step > 0 && position === groups.length - 1) {
        groups.push(rotate(ranked, seen).picks.map(item => item.slug));
        if (groups.length > 30) groups.shift();
        position = groups.length - 1;
      } else {
        position = Math.max(0, Math.min(position + step, groups.length - 1));
      }
      const all = [...ranked.picks, ...ranked.rest];
      const current = groups[position];
      const picks = current.map(slug => all.find(item => item.slug === slug));
      return {...ranked, picks, rest:all.filter(item => !current.includes(item.slug)), hasPrevious:position > 0};
    };
  }
  // Pair a search hit with the next steps in the same activity.
  const companions = {
    leave:["remind","decline"], comments:["post","ideas"], reading:["explain","quiz"],
    group:["reading","remind"], inquiry:["listing","reply"],
    weekly:["meeting","slides"], slides:["weekly","voice"], meeting:["remind","weekly"],
    remind:["meeting","decline"], resume:["english","decline"],
    post:["headline","ideas"], headline:["post","video"], ideas:["post","video"],
    voice:["video","headline"], video:["voice","ideas"],
    quiz:["mistakes","plan"], mistakes:["explain","quiz"], plan:["quiz","mistakes"],
    explain:["quiz","plan"], english:["plan","quiz"],
    food:["compare","post"], trip:["packing","post"], packing:["trip","compare"],
    compare:["reviews","listing"], decline:["remind","notice"],
    listing:["promo","video"], reply:["inquiry","reviews"], reviews:["reply","listing"],
    notice:["promo","reply"], promo:["listing","post"]
  };
  function related(matches, items) {
    if (!matches.length || matches.length > 2) return [];
    const seen = new Set(matches.map(i => i.slug));
    const result = [];
    for (const match of matches) {
      for (const slug of companions[match.slug] || []) {
        const next = items.find(item => item.slug === slug);
        if (next && !seen.has(slug)) {
          seen.add(slug);
          result.push(next);
        }
      }
    }
    return result.slice(0, 2);
  }
  // Work on a same-length copy so unrelated full-width text stays untouched.
  // Consume the boundary instead of relying on regexp lookbehind. Preserve
  // it from the original text, including full-width punctuation.
  const personal = /(?:^|[^\w.+-])(?<email>[\w.+-]{1,64}@(?:[\w-]{1,63}\.){1,6}[a-z]{2,63})(?![\w-])|(?:^|[^\d])(?<id>[1-9]\d{5}[ \t-]*(?:19|20)\d{2}(?:0[1-9]|1[0-2])(?:0[1-9]|[12]\d|3[01])[ \t-]*\d{3}[\dx])(?!\d)|(?:^|[^\d])(?<phone>(?:\+?86[ \t-]*)?1[3-9]\d[ \t-]*\d{4}[ \t-]*\d{4})(?!\d)/gi;
  function redact(text, en = false) {
    const normalized = text.replace(/[！-～]/g, ch => String.fromCharCode(ch.charCodeAt(0)-0xfee0))
      .replace(/[\u00a0\u2000-\u200b\u202f\u3000]/g, " ").replace(/[\u2010-\u2014]/g, "-");
    let value = "", cursor = 0, count = 0;
    for (const {0:match,index,groups} of normalized.matchAll(personal)) {
      const label = groups.email ? (en ? "[email]" : "[邮箱]") :
        groups.id ? (en ? "[ID number]" : "[身份证号]") : (en ? "[phone]" : "[手机号]");
      const detail = groups.email || groups.id || groups.phone;
      const end = index + match.length;
      value += text.slice(cursor, end - detail.length) + label;
      cursor = end;
      count++;
    }
    return {value:value + text.slice(cursor), count};
  }
  return {scenes,catalog,recommend,rotate,pickHistory,related,redact};
})();
